//! The folder Base works in. This program never opens it: it would migrate the
//! database under a running Base. All paths are compared as they really are,
//! without links; one that cannot be resolved is refused.

use std::ffi::OsStr;
use std::fs::Metadata;
use std::io::ErrorKind;
use std::os::unix::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};

pub const DATABASE: &str = "outdoor.sqlite";
/// The photo folders and persons.
pub const LIBRARY: &str = "photos.sqlite";
/// What SQLite writes beside a database.
const BESIDE: [&str; 4] = ["", "-wal", "-shm", "-journal"];
/// What opening a copy tidies and writes, beside the databases. All else, such as maps
/// and photos, is only read.
const WRITTEN: [&str; 2] = ["photo-previews", "photo-faces"];
const FOLDER: &str = "de.zeibig.zerogrid.base";
/// Names another folder for Base, see its `main.rs`.
const OWN_FOLDER: &str = "OUTDOOR_DATA_DIR";

/// A folder Base may work in; it need not exist.
struct Live {
    /// Without links.
    place: PathBuf,
    /// Where its name and those of the folders above it stand, each of which
    /// may be a link to somewhere else.
    names: Vec<PathBuf>,
    /// Where links in it lead: what is there is its own as well.
    links: Vec<PathBuf>,
}

impl Live {
    fn of(path: &Path) -> Result<Live, String> {
        let names = path
            .ancestors()
            .filter(|above| matches!(above.components().next_back(), Some(Component::Normal(_))))
            .map(name_place)
            .collect::<Result<_, _>>()?;
        Ok(Live {
            place: resolved(path)?,
            names,
            links: links_of(path)?,
        })
    }

    fn holds(&self, place: &Path) -> bool {
        place.starts_with(&self.place)
    }

    fn lies_in(&self, place: &Path) -> bool {
        self.place.starts_with(place) || self.names.iter().any(|name| name.starts_with(place))
    }
}

/// Refuses `data` if it is the folder of Base, lies in it or holds it, or if
/// something in it leads there. Only looks at names, links and numbers of
/// files; opens and creates nothing.
pub fn check_data(data: &Path) -> Result<(), String> {
    let place = data.canonicalize().map_err(|e| unresolved(data, &e))?;
    let folders = folders()?;
    if folders
        .iter()
        .any(|live| live.holds(&place) || live.lies_in(&place))
    {
        return Err(refused(data));
    }
    if !place.is_dir() {
        return Err(format!(
            "„{}“ ist eine Datei. Gemeint ist der Ordner, in dem sie liegt.",
            data.display()
        ));
    }
    for live in folders {
        // The same folder mounted twice, or a database with two names.
        let same = |name: &str| same_file(&place.join(name), &live.place.join(name));
        if same("") || databases().any(|name| same(&name)) {
            return Err(refused(data));
        }
        let entries = place.read_dir().map_err(|e| unresolved(data, &e))?;
        for entry in entries {
            let entry = entry.map_err(|e| unresolved(data, &e))?.path();
            if entry.is_symlink() {
                let target = entry.canonicalize().map_err(|e| unresolved(&entry, &e))?;
                if live.holds(&target) {
                    return Err(refused(&entry));
                }
                let written = entry.file_name().is_some_and(is_written);
                let mut links = live.links.iter();
                if written && links.any(|l| target.starts_with(l) || l.starts_with(&target)) {
                    return Err(format!(
                        "„{}“ ist ein Link zu etwas, das zum Datenordner von Base gehört, und dieses \
                         Programm würde dort schreiben. Mache in der Kopie einen eigenen Ordner oder \
                         eine eigene Datei daraus.",
                        entry.display()
                    ));
                }
            }
        }
    }
    Ok(())
}

/// Whether opening a data folder may change what has this name in it.
fn is_written(name: &OsStr) -> bool {
    databases().any(|database| name == database.as_str()) || WRITTEN.iter().any(|w| name == *w)
}

/// The names of the databases and of what lies beside them.
fn databases() -> impl Iterator<Item = String> {
    let names = [DATABASE, LIBRARY].into_iter();
    names.flat_map(|name| BESIDE.map(|beside| format!("{name}{beside}")))
}

/// Refuses a folder or file in the folder of Base, or where a link in that leads; it
/// need not exist.
pub fn check_outside(path: &Path) -> Result<(), String> {
    let place = resolved(path)?;
    let holds = |live: &Live| {
        let mut links = live.links.iter();
        live.holds(&place) || links.any(|link| place.starts_with(link))
    };
    match folders()?.iter().any(holds) {
        true => Err(refused(path)),
        false => Ok(()),
    }
}

/// Where the links lead that lie directly in `folder`, which need not exist. One to
/// nowhere leads to no data.
pub fn links_of(folder: &Path) -> Result<Vec<PathBuf>, String> {
    let entries = match folder.read_dir() {
        Ok(entries) => entries,
        Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {
            return Ok(Vec::new());
        }
        Err(e) => return Err(unresolved(folder, &e)),
    };
    let mut links = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| unresolved(folder, &e))?.path();
        if entry.is_symlink() {
            match entry.canonicalize() {
                Ok(place) => links.push(place),
                Err(e) if e.kind() == ErrorKind::NotFound => {}
                Err(e) => return Err(unresolved(&entry, &e)),
            }
        }
    }
    Ok(links)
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
/// have an XDG_DATA_HOME of its own, there too, and where it was told to.
fn folders() -> Result<Vec<Live>, String> {
    let set = |name: &str| {
        std::env::var_os(name)
            .filter(|dir| !dir.is_empty())
            .map(PathBuf::from)
    };
    let home = std::env::home_dir()
        .filter(|home| !home.as_os_str().is_empty())
        .ok_or("Der persönliche Ordner (HOME) ist nicht zu finden.")?;
    let mut places = vec![home.join(".local/share").join(FOLDER)];
    places.extend(set("XDG_DATA_HOME").map(|dir| dir.join(FOLDER)));
    places.extend(set(OWN_FOLDER));
    places.iter().map(|place| Live::of(place)).collect()
}

/// `path` without links, also if its end does not exist yet.
pub fn resolved(path: &Path) -> Result<PathBuf, String> {
    match path.canonicalize() {
        Ok(place) => Ok(place),
        // A link to nowhere is there and still cannot be resolved.
        Err(e) if e.kind() == ErrorKind::NotFound && !path.is_symlink() => name_place(path),
        Err(e) => Err(unresolved(path, &e)),
    }
}

/// Where the name `path` ends with stands, be it a link or not.
pub fn name_place(path: &Path) -> Result<PathBuf, String> {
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
