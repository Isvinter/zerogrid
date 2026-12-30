//! Who is on the photos: the faces are found on this computer and put together
//! to persons with numbers, for nobody knows their names here.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};

use face_prints::{Area, FaceFinder, Print};
use image::{ImageFormat, RgbImage};
use photo_library::{FaceRow, Limits, sort_out};
use picture_tools::{Failed, Format, TOOLS, upright};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{Dated, Work};

/// Of the processor, however many it has: each holds a photo of 20 MB.
const MOST_THREADS: usize = 8;
/// As Base looks at a photo: with this the likeness of faces was measured.
const SMALLER: &str = r"scale=w=min(2400\,iw):h=min(2400\,ih):force_original_aspect_ratio=decrease:flags=area+accurate_rnd+full_chroma_int,setsar=1";

/// A face as it is kept for the next run.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Face {
    /// x, y, w, h from 0 to 1.
    area: [f32; 4],
    width_px: u32,
    score: f32,
    print: Vec<u8>,
}

/// What is on a photo.
#[derive(Clone, Default, PartialEq)]
pub struct OnPhoto {
    pub faces: Vec<[f32; 4]>,
    /// By number, from 1.
    pub persons: Vec<usize>,
}

pub struct People {
    pub on_photos: HashMap<Uuid, OnPhoto>,
    /// How many faces there are of each person, the first one is number 1.
    pub sizes: Vec<usize>,
}

/// Finds the faces on all photos, but for those `work` has from before. A photo
/// that cannot be read has none. `progress` hears how many of all are done.
pub fn find(
    photos: &[Dated],
    finder: &dyn FaceFinder,
    work: &Work,
    progress: &(dyn Fn(usize, usize) + Sync),
) -> Result<People, String> {
    let next = AtomicUsize::new(0);
    let failed = AtomicBool::new(false);
    let found = Mutex::new((BTreeMap::new(), None));
    let lock = || found.lock().unwrap_or_else(PoisonError::into_inner);
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    let threads = cores.min(MOST_THREADS).min(photos.len());
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                while !failed.load(Ordering::Relaxed)
                    && let Some(photo) = photos.get(next.fetch_add(1, Ordering::Relaxed))
                {
                    let faces = faces_on(photo, finder, work);
                    let mut found = lock();
                    match faces {
                        Ok(faces) => {
                            found.0.insert(photo.id, faces);
                            progress(found.0.len(), photos.len());
                        }
                        Err(why) => {
                            found.1.get_or_insert(why);
                            failed.store(true, Ordering::Relaxed);
                        }
                    }
                }
            });
        }
    });
    let (faces, why) = found.into_inner().unwrap_or_else(PoisonError::into_inner);
    match why {
        Some(why) => Err(why),
        None => who_is_who(photos, &faces),
    }
}

fn faces_on(photo: &Dated, finder: &dyn FaceFinder, work: &Work) -> Result<Vec<Face>, String> {
    if let Some(known) = work.faces(photo.id) {
        return Ok(known);
    }
    let picture = match read(&photo.file) {
        Ok(picture) => picture,
        // Whether it can be in the calendar turns out when it is copied.
        Err(Failed::Picture(_) | Failed::TooLong(_)) => return Ok(Vec::new()),
        Err(Failed::Start(why) | Failed::Stopped(why)) => {
            return Err(format!("Ein Foto lässt sich nicht lesen: {why}"));
        }
    };
    let faces = finder
        .faces(&picture)
        .map_err(|_| "Die Suche nach Gesichtern ist gescheitert. Vielleicht fehlt Speicher.")?;
    let kept = faces.into_iter().map(|face| {
        let Area { x, y, w, h } = face.area;
        Face {
            area: [x, y, w, h],
            width_px: face.width_px,
            score: face.score,
            print: face.print.to_bytes(),
        }
    });
    let kept: Vec<Face> = kept.collect();
    work.keep_faces(photo.id, &kept)?;
    Ok(kept)
}

/// The photo, upright and at most 2400 px, read by one thread.
fn read(photo: &Path) -> Result<RgbImage, Failed> {
    let format = Format::of(photo).ok_or("no picture")?;
    let made = upright(photo, format, Some(SMALLER), true, TOOLS)?;
    let mut command = Command::new(made.get_program());
    // Options in front of the file are for reading it.
    command.args(["-filter_threads", "1", "-filter_complex_threads", "1"]);
    command.args(["-threads", "1"]).args(made.get_args());
    command.args(["-pix_fmt", "rgb24", "-c:v", "ppm", "-f", "image2pipe", "-"]);
    let picture = picture_tools::run(&mut command, TOOLS.limit)?;
    let picture = image::load_from_memory_with_format(&picture, ImageFormat::Pnm);
    Ok(picture.map_err(|_| "no whole picture")?.into_rgb8())
}

/// Puts the faces together. The ids of the faces come from the photos, and the
/// prints are always those that were written down, so the numbers are the same
/// in every run on the same photos.
fn who_is_who(photos: &[Dated], faces: &BTreeMap<Uuid, Vec<Face>>) -> Result<People, String> {
    let mut rows = Vec::new();
    let mut photo_of = HashMap::new();
    let mut on_photos: HashMap<Uuid, OnPhoto> = HashMap::new();
    for photo in photos {
        let faces = faces.get(&photo.id).into_iter().flatten();
        for (at, face) in faces.enumerate() {
            let on_photo = on_photos.entry(photo.id).or_default();
            on_photo.faces.push(face.area);
            let Some(print) = Print::from_bytes(&face.print) else {
                continue;
            };
            let id = Uuid::new_v5(&photo.id, &(at as u64).to_le_bytes());
            photo_of.insert(id, photo.id);
            rows.push(FaceRow {
                id,
                photo: photo.print,
                area: face.area,
                width_px: face.width_px,
                score: face.score,
                print,
                taken_ms: Some(photo.taken.0),
            });
        }
    }
    let threads = rayon::ThreadPoolBuilder::new()
        .num_threads(MOST_THREADS)
        .build()
        .map_err(|e| format!("Die Gesichter lassen sich nicht vergleichen: {e}"))?;
    let people = threads.install(|| sort_out(&rows, &[], &HashMap::new(), Limits::default()));
    for (number, group) in (1..).zip(&people.groups) {
        for photo in group.faces.iter().filter_map(|face| photo_of.get(face)) {
            let persons = &mut on_photos.entry(*photo).or_default().persons;
            // Twice on one photo, as in a collage.
            if !persons.contains(&number) {
                persons.push(number);
            }
        }
    }
    let sizes = people.groups.iter().map(|group| group.faces.len());
    Ok(People {
        on_photos,
        sizes: sizes.collect(),
    })
}

#[cfg(test)]
mod tests;
