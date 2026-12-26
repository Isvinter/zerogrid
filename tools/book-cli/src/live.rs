//! The folder Base works in. This program never opens it: it would migrate the
//! database under a running Base. All paths are compared as they really are,
//! without links; one that cannot be resolved is refused.

use std::fs::Metadata;
use std::io::ErrorKind;
use std::os::unix::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};

pub const DATABASE: &str = "outdoor.sqlite";
const FOLDER: &str = "de.zeibig.zerogrid.base";

/// Refuses `data` if it is the folder of Base, lies in it or holds it, or if
/// something in it leads there. Only looks at names, links and numbers of
/// files; opens and creates nothing.
pub fn check_data(data: &Path) -> Result<(), String> {
    let place = data.canonicalize().map_err(|e| unresolved(data, &e))?;
    for live in folders()? {
        if place.starts_with(&live) || live.starts_with(&place) {
            return Err(refused(data));
        }
        // The same folder mounted twice, or a database with two names.
        for name in ["", DATABASE] {
            if same_file(&place.join(name), &live.join(name)) {
                return Err(refused(data));
            }
        }
        let entries = place.read_dir().map_err(|e| unresolved(data, &e))?;
        for entry in entries {
            let entry = entry.map_err(|e| unresolved(data, &e))?.path();
            if entry.is_symlink() {
                let target = entry.canonicalize().map_err(|e| unresolved(&entry, &e))?;
                if target.starts_with(&live) {
                    return Err(refused(&entry));
                }
            }
        }
    }
    Ok(())
}

/// Refuses a folder or file in the folder of Base; it need not exist.
pub fn check_outside(path: &Path) -> Result<(), String> {
    let place = resolved(path)?;
    match folders()?.iter().any(|live| place.starts_with(live)) {
        true => Err(refused(path)),
        false => Ok(()),
    }
}

fn refused(path: &Path) -> String {
    format!(
        "„{}“ gehört zum Datenordner von Base oder enthält ihn. Dieses Programm arbeitet nur \
         mit einer Kopie; wie man sie macht, steht in docs/KOMMANDOZEILE.md, Abschnitt „Fotobuch“.",
        path.display()
    )
}

fn unresolved(path: &Path, error: &std::io::Error) -> String {
    match error.kind() {
        ErrorKind::NotFound => format!("„{}“ gibt es nicht.", path.display()),
        _ => format!("„{}“ lässt sich nicht prüfen: {error}", path.display()),
    }
}

/// Where Base may have its data: always in the home folder, for a terminal may
/// have an XDG_DATA_HOME of its own, and there too.
fn folders() -> Result<Vec<PathBuf>, String> {
    let home = std::env::home_dir()
        .filter(|home| !home.as_os_str().is_empty())
        .ok_or("Der persönliche Ordner (HOME) ist nicht zu finden.")?;
    let mut places = vec![home.join(".local/share")];
    places.extend(
        std::env::var_os("XDG_DATA_HOME")
            .filter(|dir| !dir.is_empty())
            .map(PathBuf::from),
    );
    places
        .into_iter()
        .map(|place| resolved(&place.join(FOLDER)))
        .collect()
}

/// `path` without links, also if its end does not exist yet.
fn resolved(path: &Path) -> Result<PathBuf, String> {
    match path.canonicalize() {
        Ok(place) => return Ok(place),
        // A link to nowhere is there and still cannot be resolved.
        Err(e) if e.kind() == ErrorKind::NotFound && !path.is_symlink() => {}
        Err(e) => return Err(unresolved(path, &e)),
    }
    let parent = match path.parent() {
        Some(parent) if parent.as_os_str().is_empty() => Path::new("."),
        Some(parent) => parent,
        None => return Err(format!("„{}“ lässt sich nicht prüfen.", path.display())),
    };
    match path.components().next_back() {
        Some(Component::Normal(name)) => Ok(resolved(parent)?.join(name)),
        _ => Err(format!("„{}“ gibt es nicht.", path.display())),
    }
}

fn same_file(a: &Path, b: &Path) -> bool {
    let number = |path: &Path| path.metadata().ok().map(|m: Metadata| (m.dev(), m.ino()));
    number(a).is_some() && number(a) == number(b)
}
