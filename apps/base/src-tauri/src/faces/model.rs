//! The model that makes the prints: a large file that the user has loaded. The
//! other one, which finds the faces, comes with Base.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime};

use face_prints::{AURAFACE_BYTES, AURAFACE_SHA256, FaceFinder, Model, ModelError};

use super::Code;
use super::job::Opened;
use crate::model_download::{
    Download, DownloadError, Known, MODELS_DIR, STALL_LIMIT, download, is_loopback_url, part_path,
};

const FILE: &str = "auraface-v1.onnx";
const URL: &str = "https://huggingface.co/fal/AuraFace-v1/resolve/af6d057c9b0ec4071d4c49c80e3539258798b609/glintr100.onnx";
/// Another place to load it from, for tests; only on this computer.
const URL_ENV: &str = "ZEROGRID_FACE_MODEL_URL";
/// So much stays free on the disk: the databases are on it too.
const RESERVE: u64 = 200 << 20;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Status {
    Missing,
    /// With the fraction that is there.
    Loading(f64),
    /// As far as can be seen without reading it.
    Ready,
    /// The file is not the model.
    Broken,
}

/// Gives a finder without any file.
pub type Play = Box<dyn Fn() -> Box<dyn FaceFinder> + Send + Sync>;

pub struct ModelFile {
    /// Only in the self-test: this one is always there, no file is looked at and
    /// nothing is loaded.
    played: Option<Play>,
    path: PathBuf,
    known: Known,
    stall: Duration,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    loading: Option<Arc<Loading>>,
    /// Why the last loading failed.
    problem: Option<Code>,
    /// Size and time of a file that was read and is not the model.
    broken: Option<(u64, SystemTime)>,
}

/// A loading that counts as running until this is dropped or [`ModelFile::load`]
/// is done with it.
#[derive(Default)]
pub struct Loading {
    cancel: AtomicBool,
    /// The bits of the fraction.
    fraction: AtomicU64,
}

/// The loading is over, also if it panics.
struct Over<'a>(&'a ModelFile);

impl Drop for Over<'_> {
    fn drop(&mut self) {
        let mut state = self.0.state();
        if state.loading.take().is_some() {
            state.problem = Some("unknown");
        }
    }
}

/// Where the model is loaded from; `None` if another place was asked for that is
/// not on this computer.
fn place(replaced: Option<String>) -> Option<String> {
    match replaced {
        Some(url) => is_loopback_url(&url).then_some(url),
        None => Some(URL.to_owned()),
    }
}

/// What the page knows an error of the model by.
pub fn code_of(error: ModelError) -> Code {
    match error {
        ModelError::Unreadable(ErrorKind::NotFound) => "faces_model_missing",
        ModelError::Unreadable(_) => "faces_model_unreadable",
        ModelError::Broken => "faces_model_broken",
        ModelError::Failed => "faces_failed",
    }
}

impl ModelFile {
    /// What a loading left that Base did not end is removed.
    pub fn at(data_dir: &Path) -> ModelFile {
        let known = Known {
            bytes: AURAFACE_BYTES,
            sha256: AURAFACE_SHA256,
        };
        ModelFile::with(data_dir, known, STALL_LIMIT)
    }

    /// For the self-test: `play` takes the place of the model.
    pub fn played(data_dir: &Path, play: Play) -> ModelFile {
        ModelFile {
            played: Some(play),
            ..ModelFile::at(data_dir)
        }
    }

    pub(super) fn with(data_dir: &Path, known: Known, stall: Duration) -> ModelFile {
        let path = data_dir.join(MODELS_DIR).join(FILE);
        let _ = fs::remove_file(part_path(&path));
        ModelFile {
            played: None,
            path,
            known,
            stall,
            state: Mutex::default(),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Opens the model in `file`, which takes seconds.
    pub fn open(&self, file: &Path) -> Opened {
        match &self.played {
            Some(play) => Ok(play()),
            None => Ok(Box::new(Model::open(file)?)),
        }
    }

    /// Where the user has the model loaded from. Codes: `faces_model_download`.
    pub fn url(&self) -> Result<String, Code> {
        let replaced = std::env::var_os(URL_ENV).map(|url| url.to_string_lossy().into_owned());
        let place = self.played.is_none().then(|| place(replaced));
        place.flatten().ok_or("faces_model_download")
    }

    /// Asks the disk, but does not read the file.
    pub fn status(&self) -> Status {
        if self.played.is_some() {
            return Status::Ready;
        }
        let state = self.state();
        if let Some(loading) = &state.loading {
            return Status::Loading(f64::from_bits(loading.fraction.load(Ordering::Relaxed)));
        }
        let meta = match fs::metadata(&self.path) {
            Err(e) if e.kind() == ErrorKind::NotFound => return Status::Missing,
            meta => meta,
        };
        let is_whole = meta.is_ok_and(|meta| {
            let read = meta.modified().ok().map(|time| (meta.len(), time));
            meta.is_file()
                && meta.len() == self.known.bytes
                && (state.broken.is_none() || state.broken != read)
        });
        match is_whole {
            true => Status::Ready,
            false => Status::Broken,
        }
    }

    pub fn problem(&self) -> Option<Code> {
        self.state().problem
    }

    /// The file was read, and is not the model or cannot be read to its end: so it is
    /// said until it is another one.
    pub fn note_broken(&self) {
        let meta = fs::metadata(&self.path);
        let read = meta.and_then(|meta| Ok((meta.len(), meta.modified()?)));
        self.state().broken = read.ok();
    }

    /// `None` if the model is there, or is being loaded.
    pub fn begin(&self) -> Option<Arc<Loading>> {
        if matches!(self.status(), Status::Ready | Status::Loading(_)) {
            return None;
        }
        let mut state = self.state();
        if state.loading.is_some() {
            return None;
        }
        state.problem = None;
        Some(Arc::clone(state.loading.insert(Arc::default())))
    }

    /// Loads the model; `true` if it is there then. `tell` hears that there is more
    /// of it, very often. A failure is noted, a cancel is none. Codes:
    /// `faces_model_download`, `faces_model_broken` if it is another file,
    /// `faces_model_space`, `faces_model_write`.
    pub fn load(&self, loading: &Loading, url: &str, tell: &dyn Fn()) -> bool {
        self.load_with(loading, url, tell, &core_share::free_space)
    }

    fn load_with(
        &self,
        loading: &Loading,
        url: &str,
        tell: &dyn Fn(),
        free: &dyn Fn(&Path) -> std::io::Result<u64>,
    ) -> bool {
        let _over = Over(self);
        let mut progress = |fraction: f64| {
            let bits = fraction.to_bits();
            loading.fraction.store(bits, Ordering::Relaxed);
            tell();
        };
        let is_full = || {
            let dir = self
                .path
                .parent()
                .filter(|dir| fs::create_dir_all(dir).is_ok());
            let free = dir.and_then(|dir| free(dir).ok());
            free.is_some_and(|free| free < self.known.bytes.saturating_add(RESERVE))
        };
        let loaded = match is_full() {
            true => Err("faces_model_space"),
            false => {
                let known = Some(&self.known);
                let cancel = &loading.cancel;
                let loaded = download(url, &self.path, self.stall, known, cancel, &mut progress);
                loaded.map_err(|e| match e {
                    DownloadError::Net(_) => "faces_model_download",
                    DownloadError::Other => "faces_model_broken",
                    DownloadError::File(_, e) => match e.kind() {
                        ErrorKind::StorageFull | ErrorKind::QuotaExceeded => "faces_model_space",
                        _ => "faces_model_write",
                    },
                })
            }
        };
        if let Err(code) = loaded {
            eprintln!("error: the model for faces is not loaded: {code}");
        }
        let mut state = self.state();
        state.loading = None;
        state.problem = loaded.as_ref().err().copied();
        let is_there = matches!(loaded, Ok(Download::Done));
        if is_there {
            state.broken = None;
        }
        is_there
    }

    /// Waits for nothing.
    pub fn cancel(&self) {
        if let Some(loading) = &self.state().loading {
            loading.cancel.store(true, Ordering::Relaxed);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use super::*;
    use crate::model_download::tests::{known, serve};

    const BODY: &[u8] = &[7; 200_000];

    fn model(dir: &tempfile::TempDir) -> ModelFile {
        ModelFile::with(dir.path(), known(BODY), Duration::from_secs(1))
    }

    fn load(model: &ModelFile, url: &str) -> bool {
        model.load(&model.begin().unwrap(), url, &|| {})
    }

    /// All files in the folder of the models.
    fn files(dir: &tempfile::TempDir) -> usize {
        fs::read_dir(dir.path().join("models")).unwrap().count()
    }

    #[test]
    fn the_model_is_loaded_once() {
        let dir = tempfile::tempdir().unwrap();
        let model = model(&dir);
        assert_eq!(model.status(), Status::Missing);
        let loading = model.begin().unwrap();
        assert_eq!(model.status(), Status::Loading(0.0));
        assert!(model.begin().is_none());
        let (seen, url) = (Mutex::new(Vec::new()), serve(BODY, BODY.len(), None).0);
        assert!(model.load(&loading, &url, &|| {
            seen.lock().unwrap().push(model.status())
        }));
        let seen = seen.into_inner().unwrap();
        assert_eq!(seen.last(), Some(&Status::Loading(1.0)));
        assert_eq!((model.status(), model.problem()), (Status::Ready, None));
        assert_eq!(fs::read(model.path()).unwrap(), BODY);
        assert!(model.begin().is_none());
        assert_eq!(files(&dir), 1);
    }

    #[test]
    fn a_loading_that_fails_says_why_and_can_be_tried_again() {
        let dir = tempfile::tempdir().unwrap();
        let model = model(&dir);
        let other = vec![8; BODY.len()];
        for (sent, code) in [
            (&BODY[..999], "faces_model_download"),
            (&other[..], "faces_model_broken"),
        ] {
            assert!(!load(&model, &serve(sent, BODY.len(), None).0));
            assert_eq!(
                (model.status(), model.problem()),
                (Status::Missing, Some(code))
            );
            assert_eq!(files(&dir), 0);
        }
        assert!(load(&model, &serve(BODY, BODY.len(), None).0));
        assert_eq!((model.status(), model.problem()), (Status::Ready, None));
    }

    #[test]
    fn a_cancelled_loading_leaves_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let model = model(&dir);
        let (_end, hold) = mpsc::channel();
        let (url, _) = serve(&BODY[..100_000], BODY.len(), Some(hold));
        assert!(!model.load(&model.begin().unwrap(), &url, &|| model.cancel()));
        assert_eq!((model.status(), model.problem()), (Status::Missing, None));
        assert_eq!(files(&dir), 0);
    }

    #[test]
    fn a_full_disk_is_seen_before() {
        let dir = tempfile::tempdir().unwrap();
        let model = model(&dir);
        let bytes = BODY.len() as u64;
        // Nobody would answer.
        let load = |free: u64| {
            let loading = model.begin().unwrap();
            assert!(!model.load_with(&loading, "http://127.0.0.1:1/", &|| {}, &|_| Ok(free)));
            model.problem()
        };
        assert_eq!(load(RESERVE + bytes - 1), Some("faces_model_space"));
        assert_eq!(load(RESERVE + bytes), Some("faces_model_download"));
    }

    #[test]
    fn a_folder_that_cannot_be_written_has_a_code() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("models"), "a file").unwrap();
        let model = model(&dir);
        assert!(!load(&model, "http://127.0.0.1:1/"));
        assert_eq!(model.problem(), Some("faces_model_write"));
    }

    #[test]
    fn a_changed_file_is_broken_until_it_is_loaded_again() {
        let dir = tempfile::tempdir().unwrap();
        let model = model(&dir);
        fs::create_dir(dir.path().join("models")).unwrap();
        fs::write(model.path(), "half of it").unwrap();
        assert_eq!(model.status(), Status::Broken);
        // Of the right size: only who reads it knows.
        fs::write(model.path(), vec![8; BODY.len()]).unwrap();
        assert_eq!(model.status(), Status::Ready);
        model.note_broken();
        assert_eq!(model.status(), Status::Broken);
        assert!(load(&model, &serve(BODY, BODY.len(), None).0));
        assert_eq!(model.status(), Status::Ready);
    }

    #[test]
    fn what_a_crash_left_goes() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("models")).unwrap();
        let part = part_path(model(&dir).path());
        fs::write(&part, "half").unwrap();
        assert_eq!(model(&dir).status(), Status::Missing);
        assert!(!part.exists());
    }

    #[test]
    fn only_this_computer_can_take_the_place_of_the_server() {
        assert_eq!(place(None).as_deref(), Some(URL));
        let here = "http://127.0.0.1:18799/m";
        assert_eq!(place(Some(here.into())).as_deref(), Some(here));
        for elsewhere in ["http://example.com/m", "http://127.0.0.1.example.com/m", ""] {
            assert_eq!(place(Some(elsewhere.into())), None);
        }
    }

    #[test]
    fn a_played_model_looks_at_no_file_and_loads_nothing() {
        struct Nobody;
        impl FaceFinder for Nobody {
            fn faces(&self, _: &image::RgbImage) -> Result<Vec<face_prints::Face>, ModelError> {
                Ok(Vec::new())
            }
        }
        let dir = tempfile::tempdir().unwrap();
        let model = ModelFile::played(dir.path(), Box::new(|| Box::new(Nobody)));
        assert_eq!(model.status(), Status::Ready);
        assert!(model.begin().is_none());
        assert_eq!(model.url(), Err("faces_model_download"));
        assert!(model.open(model.path()).is_ok());
        assert!(!dir.path().join("models").exists());
    }

    #[test]
    fn errors_of_the_model_have_codes() {
        for (error, code) in [
            (
                ModelError::Unreadable(ErrorKind::NotFound),
                "faces_model_missing",
            ),
            (
                ModelError::Unreadable(ErrorKind::PermissionDenied),
                "faces_model_unreadable",
            ),
            (ModelError::Broken, "faces_model_broken"),
            (ModelError::Failed, "faces_failed"),
        ] {
            assert_eq!(code_of(error), code);
        }
    }
}
