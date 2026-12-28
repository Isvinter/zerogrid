//! Saving a book as PDF.

use std::io::{self, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use core_book::{Purpose, forget_photos, too_coarse, typeset};
use core_storage::Scope;
use serde::Serialize;
use uuid::Uuid;

use super::{Books, without_path};
use crate::error::{CommandError, CommandResult};

#[derive(Debug, PartialEq, Serialize)]
pub struct SavedPdf {
    pub(super) pages: usize,
    /// Photos too coarse for print: the name of the day, and the dpi.
    pub(super) coarse: Vec<(String, u32)>,
}

impl Books {
    pub(super) fn save_pdf(
        &self,
        scope: Scope,
        id: Uuid,
        print: bool,
        to: &Path,
    ) -> CommandResult<SavedPdf> {
        let book = self.book(scope, id)?;
        // Before the pages are set, which takes a while.
        let target = Target::of(to, &self.data_dir)?;
        let purpose = match print {
            true => Purpose::Print,
            false => Purpose::Screen,
        };
        let set = typeset(&book, &self.store.folder(id), purpose);
        // The pages go with the closure, else their photos would stay.
        let made = set.and_then(|set| Ok((set.pages(), set.pdf()?)));
        // Also after a failure.
        forget_photos();
        let (pages, pdf) = made?;
        target.write(&pdf)?;
        Ok(SavedPdf {
            pages,
            coarse: too_coarse(&book),
        })
    }
}

/// Where a PDF goes.
#[derive(Debug)]
pub(super) struct Target {
    pub(super) pdf: PathBuf,
    folder: PathBuf,
    /// Whether the user agreed to replace the file: the dialog asked for the
    /// name they gave, not for the one with the ending added here.
    replace: bool,
}

impl Target {
    pub(super) fn of(path: &Path, data_dir: &Path) -> CommandResult<Target> {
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

    pub(super) fn write(&self, bytes: &[u8]) -> CommandResult<()> {
        let failed = |e: io::Error| CommandError::io("the PDF", &e);
        let mut file = tempfile::Builder::new()
            .prefix(".buch-")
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
