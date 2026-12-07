//! Regions over the network: ZeroGrid Base on the desktop shares its regions
//! (its `core-share` server) in the home network, the user's ZeroGrid Server offers
//! them over a VPN, and this app downloads them into its `maps` folder. The region
//! list merges both catalogs; each region comes from whichever offers the newest.
//!
//! The server offers `catalog.json` (the regions with version and size) and the files
//! of each region. Downloading, resuming, checking the SHA-256 checksums and switching
//! to the new version is done by `core-maps` (`RegionStore::install`); a region shows
//! up on the map only once all its files are complete and verified.
//!
//! Downloads run on their own thread and report through the event `region-download`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use core_maps::{
    CATALOG_CONNECT_TIMEOUT, DefaultFetcher, Fetcher, MapsError, Offers, Progress, RegionStore,
    read_offers,
};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

/// File in the config folder holding the address of the desktop's share.
const SOURCE_FILE_NAME: &str = "map-source.txt";
/// File in the config folder holding the address of the ZeroGrid Server. Never used
/// for pairing or sending flights: those go to Base only.
const SERVER_FILE_NAME: &str = "map-server.txt";

/// Name of the event that reports download progress and the end of a download.
pub const DOWNLOAD_EVENT: &str = "region-download";

/// Progress events are sent no more often than this.
const PROGRESS_INTERVAL: Duration = Duration::from_millis(250);

/// What a region of the list is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum RegionState {
    /// Offered by Base or the server, not on this device.
    Available,
    /// On this device and not newer at Base or the server (or neither is reachable).
    Installed,
    /// On this device, and Base or the server has a newer version.
    UpdateAvailable,
    /// Being downloaded right now.
    Downloading,
}

/// A region on this device or on offer.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RegionEntry {
    pub id: String,
    pub name: String,
    /// Size of the installed region, or of the offered one if not installed.
    pub size_bytes: u64,
    /// The newest known version: the newest Base or the server offers, else the
    /// installed one.
    pub version: String,
    pub installed_version: Option<String>,
    pub state: RegionState,
    /// The map uses the region; `false` for an installed region the user hid.
    /// Always `true` for regions not on this device.
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RegionList {
    /// The address of the share; empty if none is set.
    pub source: String,
    /// Why Base's catalog could not be read; the other regions are listed anyway.
    pub catalog_error: Option<String>,
    /// The address of the ZeroGrid Server; empty if none is set.
    pub server_source: String,
    /// Why the server's catalog could not be read; the other regions are listed anyway.
    pub server_error: Option<String>,
    /// Ordered by id.
    pub regions: Vec<RegionEntry>,
}

/// Payload of [`DOWNLOAD_EVENT`].
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadEvent {
    pub region: String,
    /// Bytes on disk so far, and of the complete region.
    pub done: u64,
    pub total: u64,
    /// `running`, `done`, `failed` or `cancelled`.
    pub state: &'static str,
    /// For `failed`: a stable code (`region_download`, `region_checksum`, ... from
    /// `core-maps`) and the message.
    pub error_code: Option<&'static str>,
    pub error: Option<String>,
}

/// The downloads running now, each with the flag that cancels it.
///
/// `Arc<AtomicBool>`: the flag is shared between the download thread, which checks it
/// after every chunk, and the command that sets it. An atomic needs no lock.
#[derive(Default)]
pub struct Downloads {
    running: Mutex<HashMap<String, Arc<AtomicBool>>>,
}

impl Downloads {
    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, Arc<AtomicBool>>> {
        self.running.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn ids(&self) -> Vec<String> {
        self.lock().keys().cloned().collect()
    }

    /// Registers a download; `None` if this region is already being downloaded.
    fn begin(&self, id: &str) -> Option<Arc<AtomicBool>> {
        let mut running = self.lock();
        if running.contains_key(id) {
            return None;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        running.insert(id.to_owned(), Arc::clone(&cancel));
        Some(cancel)
    }

    fn end(&self, id: &str) {
        self.lock().remove(id);
    }

    fn cancel(&self, id: &str) {
        if let Some(cancel) = self.lock().get(id) {
            cancel.store(true, Ordering::SeqCst);
        }
    }

    fn is_running(&self, id: &str) -> bool {
        self.lock().contains_key(id)
    }
}

/// Puts a typed address into shape: `host:port` becomes `http://host:port/`; an
/// address ending in `.json` is taken as it is. Blank means no source.
pub fn normalise_source(source: &str) -> String {
    let source = source.trim();
    if source.is_empty() {
        return String::new();
    }
    let mut out = if source.contains("://") {
        source.to_owned()
    } else {
        format!("http://{source}")
    };
    if !out.ends_with('/') && !out.ends_with(".json") {
        out.push('/');
    }
    out
}

/// A scanned text as the address of the share, if it is one: written out with
/// `http://` or `https://`, as Base shows it, and valid. Anything else (a WLAN, a
/// ticket) is no address, even where typing it would be taken as a host.
pub fn scanned_source(text: &str) -> Option<String> {
    let text = text.trim();
    let rest = text
        .strip_prefix("http://")
        .or_else(|| text.strip_prefix("https://"))?;
    if rest.is_empty() {
        return None;
    }
    let source = normalise_source(text);
    check_source(&source).ok().map(|()| source)
}

/// Checks a normalised address: only `http(s)://` with a host and no spaces.
fn check_source(source: &str) -> Result<(), String> {
    if source.is_empty() {
        return Ok(());
    }
    let rest = source
        .strip_prefix("http://")
        .or_else(|| source.strip_prefix("https://"))
        .ok_or("the address must start with http:// or https://")?;
    if rest.starts_with('/') || rest.contains(char::is_whitespace) {
        return Err("not a valid address".to_owned());
    }
    Ok(())
}

/// The addresses to read: Base, then the server. The same address twice counts as
/// Base only.
fn base_and_server<'a>(sources: &[&'a str]) -> (&'a str, &'a str) {
    let base = sources.first().copied().unwrap_or_default();
    let server = sources.get(1).copied().unwrap_or_default();
    (base, if server == base { "" } else { server })
}

/// Why `source` could not be read, if it is set and failed.
fn error_of(offers: &Offers, source: &str) -> Option<String> {
    if source.trim().is_empty() {
        return None;
    }
    offers
        .errors
        .iter()
        .find(|error| error.source == source.trim())
        .map(|error| error.reason.clone())
}

/// Installed regions merged with what the catalogs at `sources` (Base, then the
/// server; empty ones are skipped) offer.
pub fn list(
    store: &RegionStore,
    sources: &[&str],
    fetcher: &dyn Fetcher,
    downloading: &[String],
) -> RegionList {
    let (base, server) = base_and_server(sources);
    let mut regions: Vec<RegionEntry> = store
        .installed()
        .into_iter()
        .map(|region| RegionEntry {
            id: region.manifest.id.clone(),
            name: region.manifest.name,
            size_bytes: region.bytes,
            version: region.manifest.version.clone(),
            installed_version: Some(region.manifest.version),
            state: RegionState::Installed,
            enabled: region.enabled,
        })
        .collect();
    let offers = read_offers(&[base, server], fetcher);
    let catalog_error = error_of(&offers, base);
    let server_error = error_of(&offers, server);
    for offered in offers.regions.into_iter().map(|offer| offer.entry) {
        match regions.iter_mut().find(|region| region.id == offered.id) {
            // Versions are build times like `202611181120`; newer is greater.
            Some(region) => {
                if offered.version > region.version {
                    region.version = offered.version;
                    region.state = RegionState::UpdateAvailable;
                }
            }
            None => regions.push(RegionEntry {
                id: offered.id,
                name: offered.name,
                size_bytes: offered.size,
                version: offered.version,
                installed_version: None,
                state: RegionState::Available,
                enabled: true,
            }),
        }
    }
    for region in &mut regions {
        if downloading.contains(&region.id) {
            region.state = RegionState::Downloading;
        }
    }
    regions.sort_by(|a, b| a.id.cmp(&b.id));
    RegionList {
        source: base.to_owned(),
        catalog_error,
        server_source: sources.get(1).copied().unwrap_or_default().to_owned(),
        server_error,
        regions,
    }
}

/// The source to download region `id` from: the one offering its newest version. If
/// no source offers it and one could not be read, that one may have it: its read
/// error is the answer, Base's first. "Unknown region" only when all were read.
fn source_for(sources: &[&str], id: &str, fetcher: &dyn Fetcher) -> Result<String, String> {
    let (base, server) = base_and_server(sources);
    if base.trim().is_empty() && server.trim().is_empty() {
        return Err("no address set for Base or the server".to_owned());
    }
    let offers = read_offers(&[base, server], fetcher);
    if let Some(offer) = offers.regions.iter().find(|offer| offer.entry.id == id) {
        return Ok(offer.source.clone());
    }
    let failed =
        error_of(&offers, base).or_else(|| offers.errors.first().map(|e| e.reason.clone()));
    Err(failed.unwrap_or_else(|| MapsError::UnknownRegion(id.to_owned()).to_string()))
}

/// Downloads region `id` from `source` into the store in `dir`. Blocks until done.
pub fn install(
    dir: &Path,
    source: &str,
    id: &str,
    fetcher: &dyn Fetcher,
    progress: &mut dyn FnMut(Progress),
    cancel: &AtomicBool,
) -> Result<(), MapsError> {
    if source.is_empty() {
        return Err(MapsError::UnknownRegion(id.to_owned()));
    }
    let store = RegionStore::open(dir)?;
    store
        .install(source, id, fetcher, progress, cancel)
        .map(|_| ())
}

/// The address saved in `file`; empty if none.
fn load_address(file: &Path) -> String {
    std::fs::read_to_string(file)
        .map(|text| text.trim().to_owned())
        .unwrap_or_default()
}

/// Saves an address into `file` and returns it as stored; blank clears it.
fn save_address(file: PathBuf, source: &str) -> Result<String, String> {
    let source = normalise_source(source);
    check_source(&source)?;
    crate::settings::write_file(file, &source)?;
    Ok(source)
}

/// The saved address of the share in the config folder `config`; empty if none.
fn load_source_in(config: &Path) -> String {
    load_address(&config.join(SOURCE_FILE_NAME))
}

fn save_source_in(config: &Path, source: &str) -> Result<String, String> {
    save_address(config.join(SOURCE_FILE_NAME), source)
}

/// The saved address of the server in the config folder `config`; empty if none.
fn load_server_in(config: &Path) -> String {
    load_address(&config.join(SERVER_FILE_NAME))
}

fn save_server_in(config: &Path, source: &str) -> Result<String, String> {
    save_address(config.join(SERVER_FILE_NAME), source)
}

fn config_dir(app: &AppHandle) -> Result<PathBuf, String> {
    app.path()
        .app_config_dir()
        .map_err(|error| error.to_string())
}

/// The saved address of the share; empty if none.
pub fn load_source(app: &AppHandle) -> String {
    config_dir(app)
        .map(|config| load_source_in(&config))
        .unwrap_or_default()
}

/// Saves the address of the share and returns it as stored.
pub fn save_source(app: &AppHandle, source: &str) -> Result<String, String> {
    save_source_in(&config_dir(app)?, source)
}

/// The saved address of the ZeroGrid Server; empty if none.
pub fn load_server(app: &AppHandle) -> String {
    config_dir(app)
        .map(|config| load_server_in(&config))
        .unwrap_or_default()
}

/// Saves the address of the ZeroGrid Server and returns it as stored; blank clears it.
pub fn save_server(app: &AppHandle, source: &str) -> Result<String, String> {
    save_server_in(&config_dir(app)?, source)
}

fn maps_dir(app: &AppHandle) -> Result<PathBuf, String> {
    crate::maps::dir(app).ok_or_else(|| "no maps folder".to_owned())
}

/// The region list. With `catalog`, the catalogs of Base and the server are read too,
/// at the same time, which blocks (up to `CATALOG_CONNECT_TIMEOUT`, 5 s, if one is not
/// reachable); without it the list holds only the installed regions and comes at once.
pub fn regions(app: &AppHandle, catalog: bool) -> Result<RegionList, String> {
    let store = RegionStore::open(&maps_dir(app)?).map_err(|error| error.to_string())?;
    let downloading = app.state::<Downloads>().ids();
    let (source, server) = (load_source(app), load_server(app));
    let sources: [&str; 2] = if catalog {
        [&source, &server]
    } else {
        ["", ""]
    };
    let mut list = list(&store, &sources, &catalog_fetcher(), &downloading);
    list.source = source;
    list.server_source = server;
    Ok(list)
}

/// Reads catalogs; gives up on an unreachable source sooner than downloads do.
fn catalog_fetcher() -> DefaultFetcher {
    DefaultFetcher::with_connect_timeout(CATALOG_CONNECT_TIMEOUT)
}

/// Starts downloading region `id` on its own thread and returns once the source is
/// known (the catalogs are read for that). Progress and the end go out as
/// [`DOWNLOAD_EVENT`].
pub fn start_download(app: &AppHandle, id: String) -> Result<(), String> {
    let dir = maps_dir(app)?;
    // Before reading the catalogs: a second tap answers at once.
    let cancel = app
        .state::<Downloads>()
        .begin(&id)
        .ok_or_else(|| format!("region {id} is already being downloaded"))?;
    let (base, server) = (load_source(app), load_server(app));
    let source = match source_for(&[&base, &server], &id, &catalog_fetcher()) {
        Ok(source) => source,
        Err(error) => {
            app.state::<Downloads>().end(&id);
            return Err(error);
        }
    };
    let thread_app = app.clone();
    let thread_id = id.clone();
    let spawned = std::thread::Builder::new()
        .name(format!("download-{id}"))
        .spawn(move || download(&thread_app, &dir, &source, &thread_id, &cancel));
    if let Err(error) = spawned {
        // Without the thread nothing would ever end the download.
        app.state::<Downloads>().end(&id);
        return Err(error.to_string());
    }
    Ok(())
}

fn download(app: &AppHandle, dir: &Path, source: &str, id: &str, cancel: &AtomicBool) {
    let emit = |event: DownloadEvent| {
        let _ = app.emit(DOWNLOAD_EVENT, event);
    };
    let mut last = Progress {
        region: id.to_owned(),
        done: 0,
        total: 0,
    };
    let mut last_sent: Option<Instant> = None;
    let mut report = |progress: Progress| {
        if last_sent.is_none_or(|at| at.elapsed() >= PROGRESS_INTERVAL) {
            last_sent = Some(Instant::now());
            emit(DownloadEvent {
                region: progress.region.clone(),
                done: progress.done,
                total: progress.total,
                state: "running",
                error_code: None,
                error: None,
            });
        }
        last = progress;
    };
    let result = install(dir, source, id, &DefaultFetcher::new(), &mut report, cancel);
    // Before the last event: the list the page reads afterwards no longer shows
    // the region as downloading.
    app.state::<Downloads>().end(id);
    let (state, error_code, error) = match result {
        Ok(()) => ("done", None, None),
        Err(MapsError::Cancelled) => ("cancelled", None, None),
        Err(error) => {
            eprintln!("download of region {id}: {error}");
            ("failed", Some(error.code()), Some(error.to_string()))
        }
    };
    emit(DownloadEvent {
        region: id.to_owned(),
        done: last.done,
        total: last.total,
        state,
        error_code,
        error,
    });
}

/// Stops the download of a region; the part downloaded so far is kept and continued
/// by the next download.
pub fn cancel_download(app: &AppHandle, id: &str) {
    app.state::<Downloads>().cancel(id);
}

/// Shows or hides an installed region in the store in `dir`. A hidden region stays
/// on the device but the map does not use it; the choice survives restarts and updates.
pub fn set_enabled_in(dir: &Path, id: &str, enabled: bool) -> Result<(), MapsError> {
    RegionStore::open(dir)?.set_enabled(id, enabled)
}

/// Shows or hides an installed region; the map follows with the next `offline_maps`.
pub fn set_enabled(app: &AppHandle, id: &str, enabled: bool) -> Result<(), String> {
    set_enabled_in(&maps_dir(app)?, id, enabled).map_err(|error| error.to_string())
}

/// Removes an installed region from this device.
pub fn delete(app: &AppHandle, id: &str) -> Result<(), String> {
    if app.state::<Downloads>().is_running(id) {
        return Err(format!("region {id} is being downloaded"));
    }
    let store = RegionStore::open(&maps_dir(app)?).map_err(|error| error.to_string())?;
    store.delete(id).map_err(|error| error.to_string())
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use core_maps::{ArchiveInfo, CatalogEntry, Layer, RegionFile, RegionManifest, TileType};
    use sha2::{Digest, Sha256};

    const BBOX: [f64; 4] = [11.35, 47.35, 11.95, 47.8];

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("vario-share-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Writes a region package with one small base map archive into `dir/<id>`.
    fn write_package(dir: &Path, id: &str, version: &str) -> RegionManifest {
        let package = dir.join(id);
        std::fs::create_dir_all(&package).unwrap();
        let name = Layer::Basemap.file_name();
        let path = package.join(&name);
        let info = ArchiveInfo {
            tile_type: TileType::Mvt,
            bounds: BBOX,
        };
        // Different content per version, so the checksums differ.
        core_maps::write_archive(&path, vec![(7, 68, 44, version.as_bytes().to_vec())], &info)
            .unwrap();
        let data = std::fs::read(&path).unwrap();
        let sha256 = Sha256::digest(&data)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let manifest = RegionManifest {
            format: core_maps::FORMAT,
            id: id.to_owned(),
            name: format!("Region {id}"),
            bbox: BBOX,
            version: version.to_owned(),
            attribution: vec!["test".to_owned()],
            routing: None,
            template: None,
            group: None,
            search: None,
            files: vec![RegionFile {
                name,
                size: data.len() as u64,
                sha256,
            }],
            size: data.len() as u64,
        };
        std::fs::write(
            package.join("manifest.json"),
            serde_json::to_string(&manifest).unwrap(),
        )
        .unwrap();
        manifest
    }

    fn write_catalog(dir: &Path, manifests: &[&RegionManifest]) {
        let catalog = core_maps::Catalog {
            format: core_maps::FORMAT,
            regions: manifests
                .iter()
                .map(|manifest| CatalogEntry {
                    id: manifest.id.clone(),
                    name: manifest.name.clone(),
                    bbox: manifest.bbox,
                    version: manifest.version.clone(),
                    size: manifest.size,
                    path: manifest.id.clone(),
                    template: None,
                    group: None,
                })
                .collect(),
        };
        std::fs::write(
            dir.join("catalog.json"),
            serde_json::to_string(&catalog).unwrap(),
        )
        .unwrap();
    }

    /// A desktop offering `a` (version 2) and `b`, a phone with `a` (version 1).
    fn setup(name: &str) -> (PathBuf, PathBuf) {
        let desktop = temp_dir(&format!("{name}-desktop"));
        let a = write_package(&desktop, "a", "202611180000");
        let b = write_package(&desktop, "b", "202611180000");
        write_catalog(&desktop, &[&a, &b]);
        let phone = temp_dir(&format!("{name}-phone"));
        write_package(&phone, "a", "202611010000");
        (desktop, phone)
    }

    fn source(desktop: &Path) -> String {
        format!("{}/", desktop.display())
    }

    fn states(list: &RegionList) -> Vec<(&str, RegionState)> {
        list.regions
            .iter()
            .map(|region| (region.id.as_str(), region.state))
            .collect()
    }

    #[test]
    fn typed_addresses_are_normalised() {
        assert_eq!(
            normalise_source(" 192.168.1.20:8765 "),
            "http://192.168.1.20:8765/"
        );
        assert_eq!(normalise_source("http://desk:8765"), "http://desk:8765/");
        assert_eq!(
            normalise_source("http://desk/catalog.json"),
            "http://desk/catalog.json"
        );
        assert_eq!(normalise_source("   "), "");
        assert!(check_source(&normalise_source("192.168.1.20:8765")).is_ok());
        assert!(check_source(&normalise_source("ftp://desk")).is_err());
        assert!(check_source(&normalise_source("my desk")).is_err());
    }

    #[test]
    fn list_merges_installed_and_offered_regions() {
        let (desktop, phone) = setup("list");
        let store = RegionStore::open(&phone).unwrap();
        let list = list(&store, &[&source(&desktop)], &DefaultFetcher::new(), &[]);
        assert_eq!(list.catalog_error, None);
        assert_eq!(
            states(&list),
            [
                ("a", RegionState::UpdateAvailable),
                ("b", RegionState::Available)
            ]
        );
        assert_eq!(
            list.regions[0].installed_version.as_deref(),
            Some("202611010000")
        );
        assert_eq!(list.regions[0].version, "202611180000");
        assert_eq!(list.regions[1].installed_version, None);
    }

    #[test]
    fn hidden_region_stays_listed_and_hidden_after_reopen() {
        let (desktop, phone) = setup("hide");
        set_enabled_in(&phone, "a", false).unwrap();
        let store = RegionStore::open(&phone).unwrap();
        let list = list(&store, &[&source(&desktop)], &DefaultFetcher::new(), &[]);
        let enabled: Vec<(&str, bool)> = list
            .regions
            .iter()
            .map(|region| (region.id.as_str(), region.enabled))
            .collect();
        // Not installed regions count as shown.
        assert_eq!(enabled, [("a", false), ("b", true)]);
        // The map reads only the shown regions.
        assert!(crate::maps::shown(&store).is_empty());

        // An update keeps the region hidden.
        let cancel = AtomicBool::new(false);
        install(
            &phone,
            &source(&desktop),
            "a",
            &DefaultFetcher::new(),
            &mut |_| {},
            &cancel,
        )
        .unwrap();
        assert!(!RegionStore::open(&phone).unwrap().installed()[0].enabled);

        set_enabled_in(&phone, "a", true).unwrap();
        let store = RegionStore::open(&phone).unwrap();
        assert_eq!(crate::maps::shown(&store).len(), 1);
        assert!(set_enabled_in(&phone, "missing", false).is_err());
    }

    #[test]
    fn list_without_desktop_shows_installed_regions() {
        let (desktop, phone) = setup("unreachable");
        let store = RegionStore::open(&phone).unwrap();
        let none = list(&store, &[], &DefaultFetcher::new(), &[]);
        assert_eq!(none.catalog_error, None);
        assert_eq!(states(&none), [("a", RegionState::Installed)]);

        let missing = format!("{}/", desktop.join("missing").display());
        let failed = list(
            &store,
            &[&missing],
            &DefaultFetcher::new(),
            &["a".to_owned()],
        );
        assert!(failed.catalog_error.is_some());
        assert_eq!(states(&failed), [("a", RegionState::Downloading)]);
    }

    #[test]
    fn install_downloads_and_updates_regions() {
        let (desktop, phone) = setup("install");
        let cancel = AtomicBool::new(false);
        let mut reports = Vec::new();
        let mut progress = |p: Progress| reports.push((p.done, p.total));
        for id in ["a", "b"] {
            install(
                &phone,
                &source(&desktop),
                id,
                &DefaultFetcher::new(),
                &mut progress,
                &cancel,
            )
            .unwrap();
        }
        assert!(reports.last().is_some_and(|(done, total)| done == total));

        let store = RegionStore::open(&phone).unwrap();
        let list = list(&store, &[&source(&desktop)], &DefaultFetcher::new(), &[]);
        assert_eq!(
            states(&list),
            [("a", RegionState::Installed), ("b", RegionState::Installed)]
        );
        assert_eq!(
            list.regions[0].installed_version.as_deref(),
            Some("202611180000")
        );
    }

    #[test]
    fn cancelled_install_changes_nothing() {
        let (desktop, phone) = setup("cancel");
        let cancel = AtomicBool::new(true);
        let result = install(
            &phone,
            &source(&desktop),
            "b",
            &DefaultFetcher::new(),
            &mut |_| {},
            &cancel,
        );
        assert!(matches!(result, Err(MapsError::Cancelled)));
        let store = RegionStore::open(&phone).unwrap();
        assert_eq!(store.installed().len(), 1);
    }

    #[test]
    fn install_rejects_a_damaged_file() {
        let (desktop, phone) = setup("damaged");
        let file = desktop.join("b").join(Layer::Basemap.file_name());
        let mut data = std::fs::read(&file).unwrap();
        let last = data.len() - 1;
        data[last] ^= 0xff;
        std::fs::write(&file, data).unwrap();

        let cancel = AtomicBool::new(false);
        let result = install(
            &phone,
            &source(&desktop),
            "b",
            &DefaultFetcher::new(),
            &mut |_| {},
            &cancel,
        );
        assert!(
            matches!(result, Err(MapsError::Checksum { .. })),
            "{result:?}"
        );
        let store = RegionStore::open(&phone).unwrap();
        assert!(
            store
                .installed()
                .iter()
                .all(|region| region.manifest.id != "b")
        );
    }

    /// A server offering the given regions (id, version), as a catalog folder.
    fn server_with(name: &str, regions: &[(&str, &str)]) -> PathBuf {
        let server = temp_dir(&format!("{name}-server"));
        let manifests: Vec<RegionManifest> = regions
            .iter()
            .map(|(id, version)| write_package(&server, id, version))
            .collect();
        write_catalog(&server, &manifests.iter().collect::<Vec<_>>());
        server
    }

    #[test]
    fn list_adds_regions_only_the_server_offers() {
        let (desktop, phone) = setup("server-only");
        let server = server_with("server-only", &[("c", "202612010000")]);
        let store = RegionStore::open(&phone).unwrap();
        let list = list(
            &store,
            &[&source(&desktop), &source(&server)],
            &DefaultFetcher::new(),
            &[],
        );
        assert_eq!(list.catalog_error, None);
        assert_eq!(list.server_error, None);
        assert_eq!(list.source, source(&desktop));
        assert_eq!(list.server_source, source(&server));
        assert_eq!(
            states(&list),
            [
                ("a", RegionState::UpdateAvailable),
                ("b", RegionState::Available),
                ("c", RegionState::Available)
            ]
        );
        // Only the server: Base is not set.
        let alone = super::list(&store, &["", &source(&server)], &DefaultFetcher::new(), &[]);
        assert_eq!(alone.source, "");
        assert_eq!(
            states(&alone),
            [("a", RegionState::Installed), ("c", RegionState::Available)]
        );
        assert_eq!(
            source_for(&["", &source(&server)], "c", &DefaultFetcher::new()),
            Ok(source(&server))
        );
    }

    #[test]
    fn the_newer_version_on_the_server_wins() {
        let (desktop, phone) = setup("server-newer");
        let server = server_with("server-newer", &[("b", "202612010000")]);
        let store = RegionStore::open(&phone).unwrap();
        let sources = [source(&desktop), source(&server)];
        let sources: Vec<&str> = sources.iter().map(String::as_str).collect();
        let list = list(&store, &sources, &DefaultFetcher::new(), &[]);
        assert_eq!(list.regions[1].id, "b");
        assert_eq!(list.regions[1].version, "202612010000");
        // `a` is offered by Base only.
        assert_eq!(
            source_for(&sources, "a", &DefaultFetcher::new()),
            Ok(source(&desktop))
        );
        assert_eq!(
            source_for(&sources, "b", &DefaultFetcher::new()),
            Ok(source(&server))
        );

        // The download comes from the server.
        let cancel = AtomicBool::new(false);
        let from = source_for(&sources, "b", &DefaultFetcher::new()).unwrap();
        install(
            &phone,
            &from,
            "b",
            &DefaultFetcher::new(),
            &mut |_| {},
            &cancel,
        )
        .unwrap();
        let store = RegionStore::open(&phone).unwrap();
        let installed = store
            .installed()
            .into_iter()
            .find(|region| region.manifest.id == "b")
            .unwrap();
        assert_eq!(installed.manifest.version, "202612010000");
    }

    #[test]
    fn a_missing_source_sets_its_own_error() {
        let (desktop, phone) = setup("source-missing");
        let server = server_with("source-missing", &[("c", "202612010000")]);
        let missing = format!("{}/", desktop.join("missing").display());
        let store = RegionStore::open(&phone).unwrap();

        // Base down, server up: the server's regions are listed.
        let list_a = list(
            &store,
            &[&missing, &source(&server)],
            &DefaultFetcher::new(),
            &[],
        );
        assert!(list_a.catalog_error.is_some());
        assert_eq!(list_a.server_error, None);
        assert_eq!(
            states(&list_a),
            [("a", RegionState::Installed), ("c", RegionState::Available)]
        );

        // Base up, server down.
        let list_b = list(
            &store,
            &[&source(&desktop), &missing],
            &DefaultFetcher::new(),
            &[],
        );
        assert_eq!(list_b.catalog_error, None);
        assert!(list_b.server_error.is_some());
        assert_eq!(list_b.regions.len(), 2);

        // The same address twice counts as Base only.
        let same = list(&store, &[&missing, &missing], &DefaultFetcher::new(), &[]);
        assert!(same.catalog_error.is_some());
        assert_eq!(same.server_error, None);
    }

    #[test]
    fn a_region_offered_nowhere_reports_why() {
        let (desktop, _phone) = setup("nowhere");
        let server = server_with("nowhere", &[("c", "202612010000")]);
        let missing = format!("{}/", desktop.join("missing").display());
        let fetcher = DefaultFetcher::new();

        // All sources read: the region is unknown.
        let unknown = source_for(&[&source(&desktop), &source(&server)], "x", &fetcher);
        assert_eq!(
            unknown,
            Err(MapsError::UnknownRegion("x".to_owned()).to_string())
        );
        // A source down may be the one that has it: its read error is the answer,
        // Base's first.
        let down = source_for(&[&missing, &source(&server)], "x", &fetcher).unwrap_err();
        assert!(down.contains("missing"), "{down}");
        let server_down = source_for(&[&source(&desktop), &missing], "x", &fetcher).unwrap_err();
        assert!(server_down.contains("missing"), "{server_down}");
        // No source at all.
        assert!(source_for(&["", ""], "a", &fetcher).is_err());
    }

    #[test]
    fn server_address_is_saved_apart_from_the_base_address() {
        let config = temp_dir("config");
        assert_eq!(load_server_in(&config), "");
        assert_eq!(
            save_source_in(&config, "192.168.1.20:8765"),
            Ok("http://192.168.1.20:8765/".to_owned())
        );
        assert_eq!(
            save_server_in(&config, " 10.8.0.1:8770 "),
            Ok("http://10.8.0.1:8770/".to_owned())
        );
        assert!(config.join("map-server.txt").is_file());
        assert_eq!(load_server_in(&config), "http://10.8.0.1:8770/");
        assert_eq!(load_source_in(&config), "http://192.168.1.20:8765/");
        assert!(save_server_in(&config, "my server").is_err());
        assert_eq!(load_server_in(&config), "http://10.8.0.1:8770/");
        // Blank clears the server, Base stays.
        assert_eq!(save_server_in(&config, "  "), Ok(String::new()));
        assert_eq!(load_server_in(&config), "");
        assert_eq!(load_source_in(&config), "http://192.168.1.20:8765/");
    }

    #[test]
    fn a_region_downloads_only_once_at_a_time() {
        let downloads = Downloads::default();
        let cancel = downloads.begin("a").unwrap();
        assert!(downloads.begin("a").is_none());
        assert!(downloads.is_running("a"));
        downloads.cancel("a");
        assert!(cancel.load(Ordering::SeqCst));
        downloads.end("a");
        assert!(downloads.begin("a").is_some());
    }
}
