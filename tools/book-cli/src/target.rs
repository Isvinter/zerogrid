//! The files that are written, never over others by mistake.

use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use crate::live;

/// Where the PDF goes, checked before any work is done.
pub struct Target {
    pub pdf: PathBuf,
    /// What is made, such as "buch".
    what: &'static str,
    folder: PathBuf,
    force: bool,
}

impl Target {
    /// `what` is made, such as "buch"; `new`: folders that must be new or empty.
    pub fn check(
        what: &'static str,
        pdf: Option<&Path>,
        force: bool,
        new: &[&Option<PathBuf>],
    ) -> Result<Target, String> {
        let pdf =
            pdf.ok_or_else(|| format!("Es fehlt, wie das PDF heißen soll: -o <{what}.pdf>"))?;
        // So that no photo is ever replaced.
        let is_pdf = pdf
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("pdf"));
        if !is_pdf {
            return Err(format!(
                "„{}“ muss auf .pdf enden, zum Beispiel {what}.pdf.",
                pdf.display()
            ));
        }
        let folder = match pdf.parent() {
            Some(parent) if !parent.as_os_str().is_empty() => parent.to_owned(),
            _ => PathBuf::from("."),
        };
        if !folder.is_dir() {
            return Err(format!("Den Ordner „{}“ gibt es nicht.", folder.display()));
        }
        live::check_outside(&folder)?;
        if pdf.is_dir() {
            return Err(format!("„{}“ ist ein Ordner.", pdf.display()));
        }
        if !force && pdf.symlink_metadata().is_ok() {
            return Err(there_already(pdf));
        }
        for dir in new.iter().copied().flatten() {
            live::check_outside(dir)?;
            if !is_new(dir) {
                return Err(format!(
                    "„{}“ muss ein neuer oder leerer Ordner sein.",
                    dir.display()
                ));
            }
        }
        Ok(Target {
            pdf: pdf.to_owned(),
            what,
            folder,
            force,
        })
    }

    /// Writes the PDF whole or not at all.
    pub fn write(&self, pdf: &[u8]) -> Result<(), String> {
        let failed =
            |e: std::io::Error| format!("„{}“ lässt sich nicht schreiben: {e}", self.pdf.display());
        let mut file = tempfile::Builder::new()
            .prefix(&format!(".{}-", self.what))
            // As for any new file: the umask takes away what it does not allow.
            .permissions(std::fs::Permissions::from_mode(0o666))
            .tempfile_in(&self.folder)
            .map_err(failed)?;
        file.write_all(pdf).map_err(failed)?;
        file.as_file().sync_all().map_err(failed)?;
        let written = match self.force {
            true => file.persist(&self.pdf),
            false => file.persist_noclobber(&self.pdf),
        };
        written.map(drop).map_err(|e| match e.error.kind() {
            std::io::ErrorKind::AlreadyExists => there_already(&self.pdf),
            _ => failed(e.error),
        })
    }
}

fn there_already(pdf: &Path) -> String {
    format!(
        "„{}“ gibt es schon. Mit --force wird es ersetzt.",
        pdf.display()
    )
}

/// What of a PDF and of folders would be written into the folder `photos`, wherever
/// links lead; `photos` is without any.
pub fn inside<'a>(
    photos: &Path,
    pdf: Option<&'a Path>,
    folders: &[&'a Option<PathBuf>],
) -> Result<Option<&'a Path>, String> {
    // The name of the PDF is written, even if there is a link of this name.
    if let Some(pdf) = pdf
        && live::name_place(pdf)?.starts_with(photos)
    {
        return Ok(Some(pdf));
    }
    for folder in folders.iter().copied().flatten() {
        if live::resolved(folder)?.starts_with(photos) {
            return Ok(Some(folder));
        }
    }
    Ok(None)
}

/// Whether a folder is empty, or not there yet.
pub fn is_new(dir: &Path) -> bool {
    match dir.read_dir() {
        Ok(mut entries) => entries.next().is_none(),
        Err(_) => dir.symlink_metadata().is_err(),
    }
}

/// As "1,2 MB".
pub fn size_of(file: &[u8]) -> String {
    format!("{:.1} MB", file.len() as f64 / 1e6).replace('.', ",")
}

pub fn not_written(path: &Path, error: &std::io::Error) -> String {
    format!("„{}“ lässt sich nicht schreiben: {error}", path.display())
}
