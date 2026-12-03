//! Offline map regions: what the catalog offers, what is installed, downloads.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use core_maps::{
    CATALOG_CONNECT_TIMEOUT, DefaultFetcher, InstalledRegion, Layer, MapsError, Progress,
    RegionStore, Tile, read_offers,
};
use serde::{Deserialize, Serialize};

use crate::AppError;
use crate::app::{App, now_ms};

/// Settings key holding the catalog location (a URL or a directory).
const CATALOG_SOURCE_KEY: &str = "maps.catalog_source";
/// Settings key holding the address of the map package server (a URL).
const SERVER_SOURCE_KEY: &str = "maps.server_source";
/// Settings key holding the port of the home-network share.
const SHARE_PORT_KEY: &str = "share.port";
/// Settings key: whether Base switches the share on when it starts.
const SHARE_AUTOSTART_KEY: &str = "share.autostart";
/// Port of the share unless set otherwise.
const DEFAULT_SHARE_PORT: u16 = 8765;
/// Download progress is sent to the listener at most this often.
pub(crate) const PROGRESS_INTERVAL: Duration = Duration::from_millis(150);

/// Map state owned by the app.
pub(crate) struct Maps {
    store: RegionStore,
    fetcher: DefaultFetcher,
    /// Reads catalogs; gives up on an unreachable source sooner than downloads do.
    catalog_fetcher: DefaultFetcher,
    /// Cancel flags of the downloads in progress, by region id.
    downloads: Mutex<HashMap<String, Arc<AtomicBool>>>,
    /// Directory with the definitions (`<id>.json`) of regions that can be
    /// built on this device. The desktop writes them; nothing does on mobile.
    definitions: PathBuf,
}

impl Maps {
    pub(crate) fn open(dir: &Path, definitions: &Path) -> Result<Self, MapsError> {
        Ok(Maps {
            definitions: definitions.to_path_buf(),
            store: RegionStore::open(dir)?,
            fetcher: DefaultFetcher::new(),
            catalog_fetcher: DefaultFetcher::with_connect_timeout(CATALOG_CONNECT_TIMEOUT),
            downloads: Mutex::default(),
        })
    }

    pub(crate) fn store(&self) -> &RegionStore {
        &self.store
    }

    pub(crate) fn fetcher(&self) -> &DefaultFetcher {
        &self.fetcher
    }

    fn definition_path(&self, id: &str) -> PathBuf {
        self.definitions.join(format!("{id}.json"))
    }

    /// The regions that have a definition. Files that cannot be read as one
    /// are skipped.
    fn defined(&self) -> Vec<Definition> {
        let Ok(entries) = fs::read_dir(&self.definitions) else {
            return Vec::new();
        };
        entries
            .filter_map(|entry| {
                let path = entry.ok()?.path();
                let definition: Definition =
                    serde_json::from_str(&fs::read_to_string(&path).ok()?).ok()?;
                // The file name is what a build is started with.
                (path == self.definition_path(&definition.id)).then_some(definition)
            })
            .collect()
    }

    fn downloads(&self) -> std::sync::MutexGuard<'_, HashMap<String, Arc<AtomicBool>>> {
        self.downloads
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

/// The part of a region definition the region list shows.
#[derive(Deserialize)]
struct Definition {
    id: String,
    name: String,
    bbox: [f64; 4],
    /// Missing in old definitions, which are `outdoor`.
    #[serde(default)]
    template: Option<String>,
}

/// The template of packages and definitions that do not name one.
const OUTDOOR: &str = "outdoor";
/// Templates whose ids end in `-<template>`; the group is the id without it.
const SUFFIXED_TEMPLATES: [&str; 2] = ["urlaub", "fliegen"];

/// The template as the region list shows it: one of the known names; anything
/// else (missing, or from a later version) counts as outdoor.
fn known_template(template: Option<&str>) -> String {
    match template {
        Some(t @ ("urlaub" | "fliegen")) => t.to_string(),
        _ => OUTDOOR.to_string(),
    }
}

/// The group of a defined region: its id without the ending of its template.
fn definition_group(id: &str, template: &str) -> String {
    SUFFIXED_TEMPLATES
        .contains(&template)
        .then(|| id.strip_suffix(&format!("-{template}")))
        .flatten()
        .unwrap_or(id)
        .to_string()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RegionState {
    /// Defined on this device, but not built yet (or the build did not finish).
    NotBuilt,
    /// In the catalog, not on this device.
    Available,
    /// On this device and up to date (or the catalog does not list it).
    Installed,
    /// On this device; the catalog has a newer build.
    UpdateAvailable,
    /// Being downloaded right now.
    Downloading,
}

/// A region as shown in the region list.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RegionInfo {
    pub id: String,
    pub name: String,
    /// West, south, east, north in degrees.
    pub bbox: [f64; 4],
    /// Download size, or the space taken on disk for installed regions.
    pub size: u64,
    /// Build offered by the catalog, or the installed one if the catalog does not list the region.
    pub version: String,
    pub installed_version: Option<String>,
    pub state: RegionState,
    /// This device has the definition of the region and can build it.
    pub buildable: bool,
    /// The map and routing use the region. `true` for regions not installed.
    pub enabled: bool,
    /// Map template: `outdoor`, `urlaub` or `fliegen`; `outdoor` if missing or unknown.
    pub template: String,
    /// Regions of one group cover the same area with different templates.
    pub group: String,
}

/// The installed regions only, for the map; read without the catalog.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct MapOverview {
    pub regions: Vec<RegionInfo>,
    /// Attribution lines of all enabled regions, without duplicates.
    pub attribution: Vec<String>,
    /// Smallest box around all enabled regions (west, south, east, north).
    pub installed_bounds: Option<[f64; 4]>,
    /// The elevation data in use: `<id>:<sha256>` of each enabled region that
    /// has any, sorted. Changes whenever a view of the elevation may be stale.
    pub dem_regions: Vec<String>,
}

/// Everything the region list needs.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RegionsOverview {
    /// Catalog location; empty if none is configured.
    pub source: String,
    /// Why the catalog could not be read, if so. Installed regions are listed regardless.
    pub catalog_error: Option<String>,
    /// Address of the map package server; empty if none is configured.
    pub server_source: String,
    /// Why the server's catalog could not be read, if so.
    pub server_error: Option<String>,
    pub regions: Vec<RegionInfo>,
    /// Attribution lines of all enabled regions, without duplicates.
    pub attribution: Vec<String>,
    /// Smallest box around all enabled regions (west, south, east, north);
    /// there are no offline tiles outside of it.
    pub installed_bounds: Option<[f64; 4]>,
    /// The elevation data in use: `<id>:<sha256>` of each enabled region that
    /// has any, sorted. Changes whenever a view of the elevation may be stale.
    pub dem_regions: Vec<String>,
}

impl App {
    /// The configured catalog location; empty if none is set.
    pub fn catalog_source(&self) -> Result<String, AppError> {
        Ok(self
            .shared
            .inner()
            .storage
            .setting(CATALOG_SOURCE_KEY)?
            .unwrap_or_default())
    }

    /// Sets the catalog location: a URL or a directory containing `catalog.json`.
    pub fn set_catalog_source(&self, source: &str) -> Result<(), AppError> {
        Ok(self
            .shared
            .inner()
            .storage
            .set_setting(CATALOG_SOURCE_KEY, source.trim(), now_ms())?)
    }

    /// The configured address of the map package server; empty if none is set.
    pub fn server_source(&self) -> Result<String, AppError> {
        Ok(self
            .shared
            .inner()
            .storage
            .setting(SERVER_SOURCE_KEY)?
            .unwrap_or_default())
    }

    /// Sets the address of the map package server; empty clears it. Unrelated
    /// to the publish target of Base.
    pub fn set_server_source(&self, source: &str) -> Result<(), AppError> {
        Ok(self
            .shared
            .inner()
            .storage
            .set_setting(SERVER_SOURCE_KEY, source.trim(), now_ms())?)
    }

    /// The configured addresses to read catalogs from: Base, then the server.
    fn map_sources(&self) -> Result<(String, String), AppError> {
        Ok((self.catalog_source()?, self.server_source()?))
    }

    /// The port the home-network share listens on.
    pub fn share_port(&self) -> Result<u16, AppError> {
        Ok(self
            .shared
            .inner()
            .storage
            .setting(SHARE_PORT_KEY)?
            .and_then(|port| port.parse().ok())
            .unwrap_or(DEFAULT_SHARE_PORT))
    }

    pub fn set_share_port(&self, port: u16) -> Result<(), AppError> {
        Ok(self
            .shared
            .inner()
            .storage
            .set_setting(SHARE_PORT_KEY, &port.to_string(), now_ms())?)
    }

    /// Whether Base switches the share on when it starts; off unless set.
    pub fn share_autostart(&self) -> Result<bool, AppError> {
        Ok(self
            .shared
            .inner()
            .storage
            .setting(SHARE_AUTOSTART_KEY)?
            .is_some_and(|value| value == "1"))
    }

    pub fn set_share_autostart(&self, on: bool) -> Result<(), AppError> {
        Ok(self.shared.inner().storage.set_setting(
            SHARE_AUTOSTART_KEY,
            if on { "1" } else { "0" },
            now_ms(),
        )?)
    }

    /// Lists installed regions and what the catalog offers. Reads the catalog,
    /// which may take a while over the network; never fails because of it.
    pub fn regions(&self) -> Result<RegionsOverview, AppError> {
        let maps = &self.shared.maps;
        let (base, configured) = self.map_sources()?;
        // The same address twice counts as Base only.
        let server = if configured == base { "" } else { &configured };
        let offers = read_offers(&[&base, server], &maps.catalog_fetcher);
        let error_of = |address: &str| {
            (!address.is_empty())
                .then(|| offers.errors.iter().find(|e| e.source == address))
                .flatten()
                .map(|e| e.reason.clone())
        };
        let (catalog_error, server_error) = (error_of(&base), error_of(server));
        let catalog: Vec<_> = offers.regions.into_iter().map(|o| o.entry).collect();
        let MapOverview {
            regions: installed,
            attribution,
            installed_bounds,
            dem_regions,
        } = self.map_overview();
        let mut regions: BTreeMap<String, RegionInfo> = installed
            .into_iter()
            .map(|info| (info.id.clone(), info))
            .collect();
        for entry in catalog {
            match regions.get_mut(&entry.id) {
                Some(info) => {
                    if entry.version > info.version {
                        info.version = entry.version;
                        info.state = RegionState::UpdateAvailable;
                    }
                }
                None => {
                    let info = RegionInfo {
                        template: known_template(entry.template.as_deref()),
                        group: entry.group.unwrap_or_else(|| entry.id.clone()),
                        id: entry.id.clone(),
                        name: entry.name,
                        bbox: entry.bbox,
                        size: entry.size,
                        version: entry.version,
                        installed_version: None,
                        state: RegionState::Available,
                        buildable: false,
                        enabled: true,
                    };
                    regions.insert(entry.id, info);
                }
            }
        }
        for definition in maps.defined() {
            let template = known_template(definition.template.as_deref());
            regions
                .entry(definition.id.clone())
                .or_insert(RegionInfo {
                    group: definition_group(&definition.id, &template),
                    template,
                    id: definition.id,
                    name: definition.name,
                    bbox: definition.bbox,
                    size: 0,
                    version: String::new(),
                    installed_version: None,
                    state: RegionState::NotBuilt,
                    buildable: false,
                    enabled: true,
                })
                .buildable = true;
        }
        let downloading = maps.downloads();
        for info in regions
            .values_mut()
            .filter(|info| downloading.contains_key(&info.id))
        {
            info.state = RegionState::Downloading;
        }
        // Variants of one area stand together.
        let mut regions: Vec<RegionInfo> = regions.into_values().collect();
        regions.sort_by(|a, b| (&a.group, &a.id).cmp(&(&b.group, &b.id)));
        Ok(RegionsOverview {
            source: base,
            catalog_error,
            server_source: configured,
            server_error,
            regions,
            attribution,
            installed_bounds,
            dem_regions,
        })
    }

    /// The installed regions, without reading the catalog (which may need the
    /// network). Safe to call at start-up and offline.
    pub fn map_overview(&self) -> MapOverview {
        let maps = &self.shared.maps;
        let downloading = maps.downloads();
        let installed = maps.store.installed();

        let mut attribution: Vec<String> = Vec::new();
        for line in installed
            .iter()
            .filter(|region| region.enabled)
            .flat_map(|region| &region.manifest.attribution)
        {
            if !attribution.contains(line) {
                attribution.push(line.clone());
            }
        }
        let installed_bounds = installed
            .iter()
            .filter(|region| region.enabled)
            .map(|region| region.manifest.bbox)
            .reduce(|a, b| {
                [
                    a[0].min(b[0]),
                    a[1].min(b[1]),
                    a[2].max(b[2]),
                    a[3].max(b[3]),
                ]
            });

        let dem_file = Layer::Dem.file_name();
        let mut dem_regions: Vec<String> = installed
            .iter()
            .filter(|region| region.enabled)
            .flat_map(|region| {
                let id = &region.manifest.id;
                region
                    .manifest
                    .files
                    .iter()
                    .filter(|file| file.name == dem_file)
                    .map(move |file| format!("{id}:{}", file.sha256))
            })
            .collect();
        dem_regions.sort();

        let mut regions: Vec<RegionInfo> = installed
            .into_iter()
            .map(
                |InstalledRegion {
                     manifest,
                     bytes,
                     enabled,
                 }| RegionInfo {
                    template: known_template(Some(manifest.template_name())),
                    group: manifest
                        .group
                        .clone()
                        .unwrap_or_else(|| manifest.id.clone()),
                    state: if downloading.contains_key(&manifest.id) {
                        RegionState::Downloading
                    } else {
                        RegionState::Installed
                    },
                    id: manifest.id,
                    name: manifest.name,
                    bbox: manifest.bbox,
                    size: bytes,
                    version: manifest.version.clone(),
                    installed_version: Some(manifest.version),
                    buildable: false,
                    enabled,
                },
            )
            .collect();
        regions.sort_by(|a, b| a.id.cmp(&b.id));
        MapOverview {
            regions,
            attribution,
            installed_bounds,
            dem_regions,
        }
    }

    /// Enables or disables an installed region: the map, routing and
    /// elevation use enabled regions only. The choice is kept.
    pub fn set_region_enabled(&self, id: &str, enabled: bool) -> Result<(), AppError> {
        self.shared.maps.store.set_enabled(id, enabled)?;
        // The open router may belong to the old state.
        self.shared.routing.forget_region(id);
        Ok(())
    }

    /// Downloads a region from the catalog and makes it available. Blocks until
    /// done; progress goes to the listener. An interrupted download continues
    /// where it stopped when this is called again.
    pub fn install_region(&self, id: &str) -> Result<InstalledRegion, AppError> {
        let maps = &self.shared.maps;
        let (base, server) = self.map_sources()?;
        if base.is_empty() && server.is_empty() {
            return Err(AppError::NoCatalog);
        }
        // A second install of a region that is downloading answers at once.
        if maps.downloads().contains_key(id) {
            return Err(MapsError::Busy(id.to_string()).into());
        }
        let offers = read_offers(&[&base, &server], &maps.catalog_fetcher);
        let Some(source) = offers
            .regions
            .into_iter()
            .find(|offer| offer.entry.id == id)
            .map(|offer| offer.source)
        else {
            // A source that could not be read may be the one that has it: its
            // read error is the answer, Base's first.
            let failed = offers
                .errors
                .iter()
                .find(|e| e.source == base)
                .or_else(|| offers.errors.first());
            if let Some(failed) = failed {
                maps.store.catalog(&failed.source, &maps.catalog_fetcher)?;
            }
            return Err(MapsError::UnknownRegion(id.to_string()).into());
        };
        let cancel = Arc::new(AtomicBool::new(false));
        {
            let mut downloads = maps.downloads();
            if downloads.contains_key(id) {
                return Err(MapsError::Busy(id.to_string()).into());
            }
            downloads.insert(id.to_string(), Arc::clone(&cancel));
        }

        let listener = &self.shared.listener;
        let mut last_report: Option<Instant> = None;
        let mut report = |progress: Progress| {
            let finished = progress.done >= progress.total;
            if finished || last_report.is_none_or(|at| at.elapsed() >= PROGRESS_INTERVAL) {
                last_report = Some(Instant::now());
                listener.on_region_progress(&progress);
            }
        };
        let result = maps
            .store
            .install(&source, id, &maps.fetcher, &mut report, &cancel);
        maps.downloads().remove(id);
        // An update replaced the routing data the open router reads.
        self.shared.routing.forget_region(id);
        Ok(result?)
    }

    /// Stops the download of a region, if one is running. The partial download is kept.
    pub fn cancel_region_download(&self, id: &str) {
        if let Some(cancel) = self.shared.maps.downloads().get(id) {
            cancel.store(true, Ordering::SeqCst);
        }
    }

    /// Installs a region package built on this device (a directory with
    /// `manifest.json` and its files). The package is moved, not copied.
    pub fn install_local_region(&self, package: &Path) -> Result<InstalledRegion, AppError> {
        let region = self.shared.maps.store.install_local(package)?;
        // A rebuild replaced the routing data the open router reads.
        self.shared.routing.forget_region(&region.manifest.id);
        Ok(region)
    }

    /// Installs a package from a build on this device. A package of another
    /// template than the installed region of its id is refused: the region
    /// stays as it is and the package stays where it is.
    pub fn install_built_region(&self, package: &Path) -> Result<InstalledRegion, AppError> {
        self.shared.maps.store.check_template(package)?;
        self.install_local_region(package)
    }

    /// Removes an installed region from this device, and its definition if it
    /// was defined here. A region that was defined but never built only loses
    /// the definition.
    pub fn delete_region(&self, id: &str) -> Result<(), AppError> {
        let maps = &self.shared.maps;
        self.shared.routing.forget_region(id);
        let defined = maps.defined().iter().any(|definition| definition.id == id);
        match maps.store.delete(id) {
            Err(MapsError::NotInstalled(_)) if defined => {}
            result => result?,
        }
        if defined {
            let path = maps.definition_path(id);
            fs::remove_file(&path).map_err(|source| MapsError::Io { path, source })?;
        }
        Ok(())
    }

    /// Whether any installed region has the archive of `layer`.
    pub fn map_has_layer(&self, layer: Layer) -> bool {
        self.shared.maps.store.has_layer(layer)
    }

    /// A map tile from the installed regions; `None` if no region covers it.
    pub fn map_tile(&self, layer: Layer, z: u8, x: u32, y: u32) -> Result<Option<Tile>, AppError> {
        Ok(self.shared.maps.store.tile(layer, z, x, y)?)
    }
}
