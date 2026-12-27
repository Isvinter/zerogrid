//! Local transcription of voice notes with whisper.cpp's `whisper-cli`, and the
//! download of its language model. Nothing leaves the computer except that one
//! download, which the user starts.

use std::ffi::OsString;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use core_app::{App, MediaDetail};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use uuid::Uuid;

use crate::error::{CommandError, CommandResult};

/// Names the `whisper-cli` program to use instead of the one in `PATH`.
const PROGRAM_ENV: &str = "OUTDOOR_WHISPER";
/// Replaces the place the model is downloaded from.
const MODEL_URL_ENV: &str = "OUTDOOR_WHISPER_MODEL_URL";
const DEFAULT_PROGRAM: &str = "whisper-cli";
const MODEL_FILE: &str = "ggml-large-v3-turbo.bin";
const MODEL_URL: &str =
    "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3-turbo.bin";
const MODELS_DIR: &str = "models";
/// Lines of an error output a failure message carries.
const TAIL_LINES: usize = 6;
/// A download with no data for this long is given up.
const STALL_LIMIT: Duration = Duration::from_secs(60);
/// How often a waiting download looks at the cancel flag.
const CANCEL_POLL: Duration = Duration::from_secs(1);
const PROGRESS_EVENT: &str = "whisper-progress";

/// What a transcription needs, resolved once by the command layer.
#[derive(Debug, Clone)]
pub struct WhisperConfig {
    /// `None`: no `whisper-cli` found.
    pub program: Option<PathBuf>,
    pub model: PathBuf,
    /// `de` or `auto`.
    pub language: String,
}

impl WhisperConfig {
    /// Whether the program and the model are there.
    pub(crate) fn is_ready(&self) -> bool {
        self.program.is_some() && self.model.is_file()
    }
}

fn failed(message: impl Into<String>) -> CommandError {
    CommandError::new("transcribe_failed", message.into())
}

fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.metadata()
        .is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

/// The program to run: `named` (a path, or a name looked up in `path`) if given,
/// else `default` looked up in `path`. `None` if it does not exist.
fn find_program(named: Option<OsString>, path: Option<OsString>, default: &str) -> Option<PathBuf> {
    let name = PathBuf::from(named.unwrap_or_else(|| default.into()));
    if name.components().count() > 1 || name.is_absolute() {
        return is_executable(&name).then_some(name);
    }
    std::env::split_paths(&path?)
        .map(|dir| dir.join(&name))
        .find(|candidate| is_executable(candidate))
}

fn part_path(model: &Path) -> PathBuf {
    let mut name = model.as_os_str().to_owned();
    name.push(".part");
    PathBuf::from(name)
}

fn data_dir(app: &App) -> PathBuf {
    app.media_dir()
        .parent()
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf)
}

/// Resolved from the environment and the settings on every call, so a program
/// installed or a model downloaded meanwhile is noticed.
pub(crate) fn config(app: &App) -> Result<WhisperConfig, CommandError> {
    Ok(WhisperConfig {
        program: find_program(
            std::env::var_os(PROGRAM_ENV),
            std::env::var_os("PATH"),
            DEFAULT_PROGRAM,
        ),
        model: data_dir(app).join(MODELS_DIR).join(MODEL_FILE),
        language: app.whisper_language()?,
    })
}

/// Whether another program than the one in `PATH` is asked for.
pub(crate) fn is_replaced() -> bool {
    std::env::var_os(PROGRAM_ENV).is_some()
}

/// A temporary file that is removed when dropped, whatever happened.
struct Temp(PathBuf);

impl Temp {
    fn wav() -> Self {
        Temp(std::env::temp_dir().join(format!("zerogrid-whisper-{}.wav", Uuid::now_v7())))
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn tail(stderr: &[u8]) -> String {
    let text = String::from_utf8_lossy(stderr);
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    lines[lines.len().saturating_sub(TAIL_LINES)..].join("\n")
}

fn run(command: &mut Command, what: &str) -> Result<std::process::Output, CommandError> {
    let output = command
        .output()
        .map_err(|e| failed(format!("{what} cannot be started: {e}")))?;
    if output.status.success() {
        Ok(output)
    } else {
        Err(failed(format!(
            "{what} failed ({}): {}",
            output.status,
            tail(&output.stderr)
        )))
    }
}

/// Transcribes the audio of voice note `id` and stores the text with it.
pub(crate) fn transcribe(
    app: &App,
    id: Uuid,
    config: &WhisperConfig,
) -> Result<MediaDetail, CommandError> {
    let text = recognise(app, id, config)?;
    Ok(app.set_media_transcript(id, &text)?)
}

/// As [`transcribe`], but nobody asked for this note itself: a text it has, or
/// gets while it is being listened to, stays.
pub(crate) fn transcribe_if_empty(
    app: &App,
    track: Uuid,
    id: Uuid,
    config: &WhisperConfig,
) -> Result<(), CommandError> {
    if !lacks_text(app, track, id)? {
        return Ok(());
    }
    let text = recognise(app, id, config)?;
    let _alone = writing_text();
    if lacks_text(app, track, id)? {
        app.set_media_transcript(id, &text)?;
    }
    Ok(())
}

/// Whoever writes the text of a note for the user holds this, so that none
/// comes between the last look at a note and the storing of its transcript.
pub(crate) fn writing_text() -> MutexGuard<'static, ()> {
    static WRITING: Mutex<()> = Mutex::new(());
    WRITING.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Not if the note is gone.
fn lacks_text(app: &App, track: Uuid, id: Uuid) -> Result<bool, CommandError> {
    let media = app.track_detail(track)?.media;
    let note = media.into_iter().find(|medium| medium.record.id == id);
    Ok(note.is_some_and(|note| note.record.text.is_none_or(|text| text.trim().is_empty())))
}

fn recognise(app: &App, id: Uuid, config: &WhisperConfig) -> Result<String, CommandError> {
    let program = config
        .program
        .as_ref()
        .filter(|p| is_executable(p))
        .ok_or_else(|| {
            CommandError::new("whisper_missing", format!("{DEFAULT_PROGRAM} not found"))
        })?;
    if !config.model.is_file() {
        return Err(CommandError::new(
            "whisper_model_missing",
            config.model.display().to_string(),
        ));
    }
    let audio = app.media_path(id).ok_or_else(|| {
        CommandError::new("media_no_audio", "the note has no audio file".to_owned())
    })?;
    let wav = Temp::wav();
    run(
        Command::new("ffmpeg")
            .args(["-y", "-v", "error", "-i"])
            .arg(&audio)
            .args(["-ar", "16000", "-ac", "1", "-c:a", "pcm_s16le"])
            .arg(&wav.0),
        "ffmpeg",
    )?;
    let output = run(
        Command::new(program)
            .arg("-m")
            .arg(&config.model)
            .arg("-f")
            .arg(&wav.0)
            .args(["-l", &config.language, "-nt", "-np"]),
        DEFAULT_PROGRAM,
    )?;
    let text = String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    if text.is_empty() {
        return Err(failed("no speech was recognised"));
    }
    Ok(text)
}

// --- model download ------------------------------------------------------

#[derive(Debug, PartialEq)]
enum Download {
    Done,
    Cancelled,
}

fn download_error(message: impl Into<String>) -> CommandError {
    CommandError::new("whisper_download", message.into())
}

/// Downloads `url` to `model` through `model.part`: a download that fails or is
/// cancelled leaves no half model. `progress` gets the fraction 0 to 1 (only if
/// the server tells the size). The download fails after `stall` without a
/// single byte; the whole download has no time limit, as the model is large.
fn download_model(
    url: &str,
    model: &Path,
    stall: Duration,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(f64),
) -> Result<Download, CommandError> {
    let part = part_path(model);
    let result = download_to(url, &part, stall, cancel, progress);
    match result {
        Ok(Download::Done) => std::fs::rename(&part, model).map_err(|e| {
            let _ = std::fs::remove_file(&part);
            download_error(format!("{}: {e}", model.display()))
        })?,
        _ => {
            let _ = std::fs::remove_file(&part);
        }
    }
    result
}

fn download_to(
    url: &str,
    part: &Path,
    stall: Duration,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(f64),
) -> Result<Download, CommandError> {
    let io = |e: std::io::Error| download_error(format!("{}: {e}", part.display()));
    if let Some(dir) = part.parent() {
        std::fs::create_dir_all(dir).map_err(io)?;
    }
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(20)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .build()
        .into();
    let response = agent
        .get(url)
        .call()
        .map_err(|e| download_error(format!("{url}: {e}")))?;
    let total = response
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok())
        .filter(|&n| n > 0);
    // ureq has no timeout per read, so a thread does the (blocking) reads and
    // this one waits for them in short steps: it can give up on a stalled
    // connection and answer a cancel at any time. A thread stuck in a stalled
    // read ends with its socket.
    let (sender, receiver) = mpsc::channel::<std::io::Result<Vec<u8>>>();
    let mut body = response.into_body().into_reader();
    std::thread::spawn(move || {
        loop {
            let mut buffer = vec![0u8; 64 * 1024];
            match body.read(&mut buffer) {
                Ok(0) => break,
                Ok(n) => {
                    buffer.truncate(n);
                    if sender.send(Ok(buffer)).is_err() {
                        break;
                    }
                }
                Err(e) => {
                    let _ = sender.send(Err(e));
                    break;
                }
            }
        }
    });
    let mut file = std::fs::File::create(part).map_err(io)?;
    let mut done = 0u64;
    let mut last_byte = Instant::now();
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Ok(Download::Cancelled);
        }
        let wait = stall.saturating_sub(last_byte.elapsed());
        match receiver.recv_timeout(wait.min(CANCEL_POLL)) {
            Ok(Ok(chunk)) => {
                last_byte = Instant::now();
                file.write_all(&chunk).map_err(io)?;
                done += chunk.len() as u64;
                if let Some(total) = total {
                    progress((done as f64 / total as f64).min(1.0));
                }
            }
            Ok(Err(e)) => return Err(download_error(format!("{url}: {e}"))),
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if last_byte.elapsed() >= stall {
                    return Err(download_error(format!(
                        "{url}: no data for {} s",
                        stall.as_secs().max(1)
                    )));
                }
            }
            // The reader ended: the body is complete.
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    file.flush().map_err(io)?;
    if total.is_some_and(|t| t != done) {
        return Err(download_error(format!(
            "{url}: the download ended after {done} bytes"
        )));
    }
    Ok(Download::Done)
}

// --- commands --------------------------------------------------------------

/// The download in progress.
struct Running {
    cancel: AtomicBool,
    /// Bits of the fraction 0 to 1.
    progress: AtomicU64,
}

#[derive(Default)]
pub struct Whisper {
    running: Mutex<Option<Arc<Running>>>,
}

impl Whisper {
    fn running(&self) -> MutexGuard<'_, Option<Arc<Running>>> {
        self.running.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Ends a download's bookkeeping, also when it panics.
struct RunningGuard<'a>(&'a Whisper);

impl Drop for RunningGuard<'_> {
    fn drop(&mut self) {
        *self.0.running() = None;
    }
}

#[derive(Serialize)]
pub struct WhisperStatus {
    /// Path of the program found; `None` if there is none.
    program: Option<String>,
    model: bool,
    model_size_bytes: u64,
    /// Fraction 0 to 1 of the running model download.
    downloading: Option<f64>,
    /// `de` or `auto`.
    language: String,
}

#[tauri::command]
pub async fn whisper_status(
    app: State<'_, App>,
    whisper: State<'_, Whisper>,
) -> CommandResult<WhisperStatus> {
    let config = config(&app)?;
    let size = std::fs::metadata(&config.model)
        .ok()
        .filter(|m| m.is_file())
        .map(|m| m.len());
    Ok(WhisperStatus {
        program: config.program.map(|p| p.display().to_string()),
        model: size.is_some(),
        model_size_bytes: size.unwrap_or(0),
        downloading: whisper
            .running()
            .as_ref()
            .map(|r| f64::from_bits(r.progress.load(Ordering::Relaxed))),
        language: config.language,
    })
}

/// Sets the language voice notes are transcribed in: `de` or `auto`.
#[tauri::command]
pub async fn whisper_set_language(app: State<'_, App>, language: String) -> CommandResult<()> {
    Ok(app.set_whisper_language(&language)?)
}

/// Downloads the model; the progress comes as `whisper-progress` events (a
/// fraction 0 to 1). Returns whether the model is there afterwards: `false` if
/// the download was cancelled. A second call while one runs is an error.
#[tauri::command]
pub async fn whisper_download_model(handle: AppHandle) -> CommandResult<bool> {
    tauri::async_runtime::spawn_blocking(move || {
        let app = handle.state::<App>();
        let whisper = handle.state::<Whisper>();
        let config = config(&app)?;
        if config.model.is_file() {
            return Ok(true);
        }
        let running = Arc::new(Running {
            cancel: AtomicBool::new(false),
            progress: AtomicU64::new(0f64.to_bits()),
        });
        {
            let mut slot = whisper.running();
            if slot.is_some() {
                return Err(download_error("a download is already running"));
            }
            *slot = Some(running.clone());
        }
        let _guard = RunningGuard(&whisper);
        let url = std::env::var(MODEL_URL_ENV).unwrap_or_else(|_| MODEL_URL.to_owned());
        let mut last_sent = -1.0;
        let outcome = download_model(
            &url,
            &config.model,
            STALL_LIMIT,
            &running.cancel,
            &mut |p| {
                running.progress.store(p.to_bits(), Ordering::Relaxed);
                if p - last_sent >= 0.01 || p >= 1.0 {
                    last_sent = p;
                    if let Err(e) = handle.emit(PROGRESS_EVENT, p) {
                        eprintln!("error: cannot emit {PROGRESS_EVENT}: {e}");
                    }
                }
            },
        )?;
        Ok(outcome == Download::Done)
    })
    .await
    .map_err(|e| CommandError::task(&e))?
}

#[tauri::command]
pub async fn whisper_cancel(whisper: State<'_, Whisper>) -> CommandResult<()> {
    if let Some(running) = whisper.running().as_ref() {
        running.cancel.store(true, Ordering::Relaxed);
    }
    Ok(())
}

/// Whether `url` is an HTTP address of this computer. Parsed, not compared by
/// prefix: `http://127.0.0.1.example.com` is somewhere else.
fn is_loopback_url(url: &str) -> bool {
    tauri::Url::parse(url).is_ok_and(|url| {
        matches!(url.scheme(), "http" | "https")
            && matches!(url.host_str(), Some("127.0.0.1" | "[::1]" | "localhost"))
    })
}

/// Whether the self-test may download the model: only from this computer, as
/// the real download is for the user to start.
#[tauri::command]
pub fn selftest_model_download() -> bool {
    std::env::var(MODEL_URL_ENV).is_ok_and(|url| is_loopback_url(&url))
}

#[tauri::command]
pub async fn media_transcribe(handle: AppHandle, id: Uuid) -> CommandResult<MediaDetail> {
    tauri::async_runtime::spawn_blocking(move || {
        // The text goes to the note of the account that asked for it.
        let accounts = handle.state::<crate::account::Accounts>();
        let _job = accounts.job();
        let app = handle.state::<App>();
        transcribe(&app, id, &config(&app)?)
    })
    .await
    .map_err(|e| CommandError::task(&e))?
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::ffmpeg_available;
    use core_app::{AppListener, MediaInput, RecordingStatus};
    use core_location::{Fix, SourceStatus};
    use core_storage::{MediaKind, MediaSource};
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::os::unix::fs::PermissionsExt;
    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    #[test]
    fn only_loopback_urls_allow_the_download_test() {
        for url in [
            "http://127.0.0.1:18799/model.bin",
            "http://localhost/model.bin",
            "HTTP://LOCALHOST:80/m",
            "http://[::1]:8080/m",
            "https://127.0.0.1/m",
        ] {
            assert!(is_loopback_url(url), "{url}");
        }
        for url in [
            MODEL_URL,
            "http://127.0.0.1.example.com/m",
            "http://localhost.example.com/m",
            "http://127.0.0.1@example.com/m",
            "http://localhost:80@example.com/m",
            "http://example.com/127.0.0.1",
            "http://example.com/?http://localhost/",
            "http://192.168.2.1/m",
            "http://0.0.0.0/m",
            "file:///tmp/m",
            "file://localhost/tmp/m",
            "127.0.0.1:18799/m",
            "localhost",
            "",
        ] {
            assert!(!is_loopback_url(url), "{url}");
        }
    }

    struct Quiet;

    impl AppListener for Quiet {
        fn on_position(&self, _: &Fix) {}
        fn on_recording(&self, _: &RecordingStatus) {}
        fn on_source_status(&self, _: &SourceStatus) {}
        fn on_error(&self, _: &str) {}
    }

    const GPX: &str = r#"<?xml version="1.0"?><gpx version="1.1" creator="t"><trk><trkseg>
        <trkpt lat="47.0" lon="11.0"><time>2027-01-15T08:00:00Z</time></trkpt>
        <trkpt lat="47.001" lon="11.0"><time>2027-01-15T08:01:00Z</time></trkpt>
        </trkseg></trk></gpx>"#;

    fn dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("base-whisper-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// An app with a track, and a config pointing at `program` and an empty model.
    fn open(name: &str, program: Option<PathBuf>) -> (App, Uuid, WhisperConfig) {
        let dir = dir(name);
        let app = App::open(&dir.join("outdoor.sqlite"), Arc::new(Quiet)).unwrap();
        let track = app
            .import_gpx(GPX, Some(core_track::Activity::Hike))
            .unwrap()[0]
            .id;
        let model = dir.join("models").join(MODEL_FILE);
        std::fs::create_dir_all(model.parent().unwrap()).unwrap();
        std::fs::write(&model, b"").unwrap();
        let config = WhisperConfig {
            program,
            model,
            language: "de".to_owned(),
        };
        (app, track, config)
    }

    fn fake() -> Option<PathBuf> {
        Some(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake-whisper.sh"))
    }

    /// Adds the fixture voice note, or one without audio.
    fn voice(app: &App, track: Uuid, with_audio: bool) -> Uuid {
        let file = with_audio.then(|| {
            let source =
                Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/tours/src/voice.m4a");
            let name = format!("media/{}.m4a", Uuid::now_v7());
            let target = app.media_dir().parent().unwrap().join(&name);
            std::fs::copy(source, target).unwrap();
            name
        });
        app.add_track_media(
            track,
            None,
            MediaInput {
                kind: MediaKind::Voice,
                source: MediaSource::Spoken,
                file,
                text: (!with_audio).then(|| "Nur Text".to_owned()),
                time_ms: None,
                lat: None,
                lon: None,
            },
        )
        .unwrap()
        .record
        .id
    }

    fn script(dir: &Path, body: &str) -> PathBuf {
        let path = dir.join("script.sh");
        std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    #[test]
    fn missing_program_is_reported() {
        let (app, track, mut config) = open("no-program", Some(PathBuf::from("/nonexistent")));
        let id = voice(&app, track, true);
        assert_eq!(
            transcribe(&app, id, &config).unwrap_err().code,
            "whisper_missing"
        );
        config.program = None;
        assert_eq!(
            transcribe(&app, id, &config).unwrap_err().code,
            "whisper_missing"
        );
    }

    #[test]
    fn program_is_found_by_env_or_path() {
        let dir = dir("resolve");
        let tool = script(&dir, "");
        let dirs = std::env::join_paths([Path::new("/nonexistent"), dir.as_path()]).unwrap();
        // `script.sh` is the name here; the default name is looked up the same way.
        assert_eq!(
            find_program(Some(tool.clone().into()), None, "x"),
            Some(tool.clone())
        );
        assert_eq!(find_program(Some("/nonexistent".into()), None, "x"), None);
        assert_eq!(
            find_program(None, Some(dirs.clone()), "script.sh"),
            Some(tool.clone())
        );
        assert_eq!(
            find_program(Some("script.sh".into()), Some(dirs), "x"),
            Some(tool)
        );
        assert_eq!(find_program(None, None, "script.sh"), None);
    }

    #[test]
    fn missing_model_is_reported() {
        let (app, track, config) = open("no-model", fake());
        std::fs::remove_file(&config.model).unwrap();
        let id = voice(&app, track, true);
        assert_eq!(
            transcribe(&app, id, &config).unwrap_err().code,
            "whisper_model_missing"
        );
    }

    #[test]
    fn transcribes_with_fake_whisper() {
        if !ffmpeg_available() {
            eprintln!("skipped: ffmpeg is not installed");
            return;
        }
        let (app, track, config) = open("fake", fake());
        let id = voice(&app, track, true);
        let detail = transcribe(&app, id, &config).unwrap();
        assert_eq!(
            detail.record.text.as_deref(),
            Some("Abzweig zur Hütte ist zu.")
        );
        assert!(detail.record.transcribed);
    }

    #[test]
    fn note_without_audio_is_refused() {
        let (app, track, config) = open("no-audio", fake());
        let id = voice(&app, track, false);
        assert_eq!(
            transcribe(&app, id, &config).unwrap_err().code,
            "media_no_audio"
        );
    }

    #[test]
    fn language_and_files_reach_whisper() {
        if !ffmpeg_available() {
            eprintln!("skipped: ffmpeg is not installed");
            return;
        }
        let (app, track, mut config) = open("args", None);
        let out = dir("args-out").join("args");
        config.program = Some(script(
            out.parent().unwrap(),
            &format!("echo \"$@\" > {}; echo hi", out.display()),
        ));
        let id = voice(&app, track, true);
        transcribe(&app, id, &config).unwrap();
        let args = std::fs::read_to_string(&out).unwrap();
        assert!(args.contains("-l de -nt -np"), "{args}");
        assert!(
            args.contains(&format!("-m {}", config.model.display())),
            "{args}"
        );
        config.language = "auto".to_owned();
        transcribe(&app, id, &config).unwrap();
        assert!(std::fs::read_to_string(&out).unwrap().contains("-l auto"));
        // The temporary audio is gone again.
        let wav = args
            .split("-f ")
            .nth(1)
            .unwrap()
            .split_whitespace()
            .next()
            .unwrap();
        assert!(!Path::new(wav).exists(), "{wav}");
    }

    #[test]
    fn failing_whisper_reports_the_end_of_its_errors() {
        if !ffmpeg_available() {
            eprintln!("skipped: ffmpeg is not installed");
            return;
        }
        let (app, track, mut config) = open("fails", None);
        config.program = Some(script(
            &dir("fails-script"),
            "for i in 1 2 3 4 5 6 7 8; do echo \"line $i\" >&2; done; exit 3",
        ));
        let id = voice(&app, track, true);
        let error = transcribe(&app, id, &config).unwrap_err();
        assert_eq!(error.code, "transcribe_failed");
        assert!(error.message.contains("line 8"), "{}", error.message);
        assert!(!error.message.contains("line 1\n"), "{}", error.message);
        assert_eq!(app.track_detail(track).unwrap().media[0].record.text, None);
    }

    #[test]
    fn empty_transcript_is_a_failure() {
        if !ffmpeg_available() {
            eprintln!("skipped: ffmpeg is not installed");
            return;
        }
        let (app, track, mut config) = open("empty", None);
        config.program = Some(script(&dir("empty-script"), "echo '   '"));
        let id = voice(&app, track, true);
        let error = transcribe(&app, id, &config).unwrap_err();
        assert_eq!(error.code, "transcribe_failed");
        assert!(!error.message.is_empty());
    }

    /// Serves `body_len` bytes once, then stops.
    fn serve(body_len: usize) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/model.bin", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            let Ok((mut stream, _)) = listener.accept() else {
                return;
            };
            let mut request = [0u8; 2048];
            let _ = stream.read(&mut request);
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Length: {body_len}\r\nConnection: close\r\n\r\n"
            );
            let _ = stream.write_all(head.as_bytes());
            let chunk = vec![7u8; 16 * 1024];
            let mut left = body_len;
            while left > 0 {
                let n = left.min(chunk.len());
                if stream.write_all(&chunk[..n]).is_err() {
                    return;
                }
                left -= n;
            }
        });
        url
    }

    #[test]
    fn download_writes_part_then_model() {
        let dir = dir("download");
        let model = dir.join("models").join(MODEL_FILE);
        let url = serve(1_000_000);
        let cancel = AtomicBool::new(false);
        let mut seen = Vec::new();
        let outcome = download_model(&url, &model, STALL, &cancel, &mut |p| seen.push(p)).unwrap();
        assert_eq!(outcome, Download::Done);
        assert_eq!(std::fs::metadata(&model).unwrap().len(), 1_000_000);
        assert!(!part_path(&model).exists());
        assert!(seen.len() > 1 && seen.windows(2).all(|w| w[0] <= w[1]));
        assert!((seen[seen.len() - 1] - 1.0).abs() < 1e-9);
    }

    #[test]
    fn cancelled_download_leaves_no_model() {
        let dir = dir("cancel");
        let model = dir.join("models").join(MODEL_FILE);
        let url = serve(1_000_000);
        let cancel = AtomicBool::new(false);
        let outcome = download_model(&url, &model, STALL, &cancel, &mut |_| {
            cancel.store(true, Ordering::Relaxed);
        })
        .unwrap();
        assert_eq!(outcome, Download::Cancelled);
        assert!(!model.exists());
        assert!(!part_path(&model).exists());
    }

    const STALL: Duration = Duration::from_secs(1);

    /// Sends the headers and a few bytes, then nothing; the socket stays open
    /// until the test ends.
    fn serve_then_stall() -> (String, mpsc::Sender<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/m", listener.local_addr().unwrap());
        let (end, ended) = mpsc::channel::<()>();
        std::thread::spawn(move || {
            if let Ok((mut s, _)) = listener.accept() {
                let mut b = [0u8; 1024];
                let _ = s.read(&mut b);
                let _ = s.write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Length: 5000000\r\nConnection: close\r\n\r\nabc",
                );
                let _ = ended.recv();
            }
        });
        (url, end)
    }

    #[test]
    fn stalled_download_fails_and_leaves_no_model() {
        let dir = dir("stalled");
        let model = dir.join("models").join(MODEL_FILE);
        let (url, _end) = serve_then_stall();
        let cancel = AtomicBool::new(false);
        let started = Instant::now();
        let error = download_model(&url, &model, STALL, &cancel, &mut |_| {}).unwrap_err();
        assert_eq!(error.code, "whisper_download");
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "{:?}",
            started.elapsed()
        );
        assert!(!model.exists());
        assert!(!part_path(&model).exists());
    }

    #[test]
    fn cancel_during_a_stall_is_prompt() {
        let dir = dir("stalled-cancel");
        let model = dir.join("models").join(MODEL_FILE);
        let (url, _end) = serve_then_stall();
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            flag.store(true, Ordering::Relaxed);
        });
        let started = Instant::now();
        // A stall limit far longer than the test: only the cancel can end it.
        let outcome =
            download_model(&url, &model, Duration::from_secs(60), &cancel, &mut |_| {}).unwrap();
        assert_eq!(outcome, Download::Cancelled);
        assert!(
            started.elapsed() < Duration::from_secs(3),
            "{:?}",
            started.elapsed()
        );
        assert!(!model.exists());
        assert!(!part_path(&model).exists());
    }

    #[test]
    fn truncated_download_leaves_no_model() {
        let dir = dir("truncated");
        let model = dir.join("models").join(MODEL_FILE);
        // Announces more than it sends.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/m", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            if let Ok((mut s, _)) = listener.accept() {
                let mut b = [0u8; 1024];
                let _ = s.read(&mut b);
                let _ = s.write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Length: 5000\r\nConnection: close\r\n\r\nabc",
                );
            }
        });
        let cancel = AtomicBool::new(false);
        let error = download_model(&url, &model, STALL, &cancel, &mut |_| {}).unwrap_err();
        assert_eq!(error.code, "whisper_download");
        assert!(!model.exists());
        assert!(!part_path(&model).exists());
    }
}
