//! The PDF of a book, a calendar or a review, where the user wants it.

use std::io::{self, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::books::without_path;
use crate::error::{CommandError, CommandResult};

#[derive(Debug, PartialEq, Serialize)]
pub struct SavedPdf {
    pub pages: usize,
    /// Photos too coarse for print: the name of the day or page, and the dpi.
    pub coarse: Vec<(String, u32)>,
}

/// Where a PDF goes.
#[derive(Debug)]
pub struct Target {
    pub pdf: PathBuf,
    folder: PathBuf,
    /// Whether the user agreed to replace the file: the dialog asked for the
    /// name they gave, not for the one with the ending added here.
    replace: bool,
}

impl Target {
    pub fn of(path: &Path, data_dir: &Path) -> CommandResult<Target> {
        let is_pdf = path
            .extension()
            .is_some_and(|end| end.eq_ignore_ascii_case("pdf"));
        let no_file = || CommandError::new("io", "there is no name for the file");
        let mut name = path.file_name().ok_or_else(no_file)?.to_owned();
        if !is_pdf {
            name.push(".pdf");
        }
        let pdf = path.with_file_name(name);
        let folder = match pdf.parent() {
            Some(folder) if !folder.as_os_str().is_empty() => folder.to_owned(),
            _ => PathBuf::from("."),
        };
        let real = |folder: &Path| {
            folder
                .canonicalize()
                .map_err(|e| CommandError::io("the folder", &e))
        };
        if real(&folder)?.starts_with(real(data_dir)?) {
            return Err(CommandError::new(
                "in_data_folder",
                "this folder belongs to Base",
            ));
        }
        if !is_pdf && pdf.symlink_metadata().is_ok() {
            return Err(exists());
        }
        Ok(Target {
            pdf,
            folder,
            replace: is_pdf,
        })
    }

    pub fn write(&self, bytes: &[u8]) -> CommandResult<()> {
        let failed = |e: io::Error| CommandError::io("the PDF", &e);
        let mut file = tempfile::Builder::new()
            .prefix(".zerogrid-")
            // As for any new file: the umask takes away what it does not allow.
            .permissions(std::fs::Permissions::from_mode(0o666))
            .tempfile_in(&self.folder)
            .map_err(|e| failed(without_path(e)))?;
        file.write_all(bytes).map_err(|e| failed(without_path(e)))?;
        file.as_file().sync_all().map_err(failed)?;
        let written = match self.replace {
            true => file.persist(&self.pdf),
            false => file.persist_noclobber(&self.pdf),
        };
        written.map(drop).map_err(|e| match e.error.kind() {
            io::ErrorKind::AlreadyExists => exists(),
            _ => failed(e.error),
        })
    }
}

fn exists() -> CommandError {
    CommandError::new("exists", "there is such a file already")
}
