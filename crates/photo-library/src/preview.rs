//! Small pictures of the photos, in the data folder: `photo-previews/ab/<print>.jpg`.
//! They belong to a content, not to an account, and can always be made again.

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

use picture_tools::{Failed, Format, Tools, run, upright};
use uuid::Uuid;

const DIR: &str = "photo-previews";
/// In it: those not yet in their place. What a crash leaves there goes at the next start.
const NEW: &str = "new";
/// At most 400 px on the longer side, never larger than the photo is.
const SMALLER: &str =
    r"scale=w=min(400\,iw):h=min(400\,ih):force_original_aspect_ratio=decrease,setsar=1";

/// The folder of the previews.
pub(crate) struct Previews(PathBuf);

/// A preview not yet in its place; without that it goes with this.
pub(crate) struct Made(PathBuf);

impl Drop for Made {
    fn drop(&mut self) {
        // Not there any more once it is in its place.
        let _ = fs::remove_file(&self.0);
    }
}

impl Previews {
    pub fn open(data_dir: &Path) -> Previews {
        let dir = data_dir.join(DIR);
        let _ = fs::remove_dir_all(dir.join(NEW));
        Previews(dir)
    }

    pub fn path(&self, print: &[u8; 32]) -> PathBuf {
        let name: String = print.iter().map(|byte| format!("{byte:02x}")).collect();
        self.0.join(&name[..2]).join(name + ".jpg")
    }

    /// Whether there is one. An empty one, as a full disk or a power cut may
    /// leave it, is none.
    pub fn has(&self, print: &[u8; 32]) -> bool {
        fs::metadata(self.path(print)).is_ok_and(|meta| meta.len() > 0)
    }

    /// Makes the preview of a photo. `None` if that failed for a reason that
    /// says nothing of the photo, such as no ffmpeg; [`Failed::Picture`] else.
    pub fn make(
        &self,
        photo: &Path,
        format: Format,
        tools: Tools<'_>,
    ) -> Result<Option<Made>, Failed> {
        let drawn = upright(photo, format, Some(SMALLER), true, tools).and_then(|mut command| {
            command.args(["-map_metadata", "-1", "-q:v", "4"]);
            command.args(["-c:v", "mjpeg", "-f", "image2pipe", "-"]);
            run(&mut command, tools.limit)
        });
        let picture = match drawn {
            Ok(picture) if Format::from_head(&picture) == Some(Format::Jpeg) => picture,
            Ok(_) => return Err(Failed::Picture(String::new())),
            Err(failed @ Failed::Picture(_)) => return Err(failed),
            Err(_) => return Ok(None),
        };
        let dir = self.0.join(NEW);
        let made = Made(dir.join(Uuid::now_v7().to_string()));
        let written = fs::create_dir_all(&dir).and_then(|()| {
            let mut file = File::create(&made.0)?;
            file.write_all(&picture)?;
            // On the disk before it gets its name, so that none is ever cut off.
            file.sync_all()
        });
        Ok(written.is_ok().then_some(made))
    }

    /// If it fails, the next reading makes the preview again.
    pub fn put(&self, print: &[u8; 32], made: &Made) {
        let path = self.path(print);
        if let Some(dir) = path.parent() {
            let _ = fs::create_dir_all(dir).and_then(|()| fs::rename(&made.0, &path));
        }
    }

    pub fn remove(&self, print: &[u8; 32]) {
        let _ = fs::remove_file(self.path(print));
    }
}
