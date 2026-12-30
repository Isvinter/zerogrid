//! A plain folder as the source of a book: pictures, GPX tracks and notes.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use core_gpx::parse_gpx;
use core_track::{Activity, StatsParams, Track, compute_section_stats};
use picture_tools::EXTENSIONS;
use picture_tools::metadata::read_exif;
use time::{Date, Month, PrimitiveDateTime, Time};
use uuid::Uuid;

use crate::BookError;
use crate::exif::{place, taken};
use crate::source::{Note, Photo, Problem, Source, Tour};
use crate::when::LocalTime;

/// Pictures and videos that cannot be in a book, which the user may miss.
const OTHER_FORMATS: [&str; 34] = [
    "dng", "tif", "tiff", "gif", "bmp", "avif", "jxl", // pictures
    "mov", "mp4", "m4v", "avi", "mkv", "webm", "3gp", "mts", // videos
    "3fr", "arw", "cr2", "cr3", "crw", "dcr", "erf", "iiq", "kdc", "mrw", "nef", "nrw", "orf",
    "pef", "raf", "raw", "rw2", "sr2", "srw", // as cameras keep them
];

/// Reads the files of `dir`, not of folders in it. Hidden files and other types
/// are left out; how many pictures and videos those are is a problem, told in
/// German. `zone` gives the computer's offset in minutes at a UTC time.
pub fn from_folder(dir: &Path, zone: &dyn Fn(i64) -> i32) -> Result<Source, BookError> {
    let files = files(dir).map_err(|e| BookError::Folder(format!("{}: {e}", dir.display())))?;
    let mut source = Source {
        title: title(dir),
        ..Source::default()
    };
    let mut tracks = Vec::new();
    // Where photos say their offset: the day and the offset.
    let mut offsets = Vec::new();
    let mut other_formats = Vec::new();
    for file in files {
        let name = file.file_name().unwrap_or_default();
        let shown = name.to_string_lossy().into_owned();
        if shown.starts_with('.') {
            continue;
        }
        let kind = ending(&file);
        match kind.as_str() {
            "gpx" => match read_tracks(&file) {
                Ok(read) => {
                    for (i, track) in read.into_iter().enumerate() {
                        // A '/' is in no file name, so no other file has this.
                        let mut key = name.as_encoded_bytes().to_vec();
                        if i > 0 {
                            key.extend(format!("/{i}").bytes());
                        }
                        tracks.push((id(&key), track));
                    }
                }
                Err(why) => source
                    .problems
                    .push(Problem::Other(format!("{shown}: {why}"))),
            },
            "txt" => match std::fs::read_to_string(&file) {
                Ok(text) => {
                    let text = text.trim_start_matches('\u{feff}').trim();
                    if !text.is_empty() {
                        source.notes.push(Note {
                            taken: date_of_name(&shown),
                            tour: None,
                            text: text.to_owned(),
                        });
                    }
                }
                Err(e) => source.problems.push(Problem::Other(format!(
                    "{shown}: Diese Notiz lässt sich nicht lesen ({e})"
                ))),
            },
            kind if EXTENSIONS.contains(&kind) => {
                let found = read_exif(&file);
                let taken = taken(&found);
                if let Some(t) = taken
                    && let Some(offset) = t.offset_min
                {
                    offsets.push((t.local, offset));
                }
                source.photos.push(Photo {
                    id: id(name.as_encoded_bytes()),
                    tour: None,
                    taken: taken.map(|t| t.local),
                    place: place(&found),
                    file,
                });
            }
            _ if OTHER_FORMATS.contains(&kind.as_str()) => other_formats.push(kind),
            _ => {}
        }
    }
    source.problems.extend(in_other_formats(&other_formats));
    // Stable, so photos of the same time stay in the order of their files.
    offsets.sort_by_key(|(time, _)| *time);
    source.tours = tracks
        .into_iter()
        .map(|(id, track)| tour(id, track, &offsets, zone))
        .collect();
    if source.tours.is_empty() && source.photos.is_empty() && source.notes.is_empty() {
        return Err(BookError::NoContent(source.problems));
    }
    Ok(source)
}

/// The pictures and videos of `dir` that [`from_folder`] leaves out: the ending
/// of each, in small letters.
pub fn other_formats(dir: &Path) -> Result<Vec<String>, BookError> {
    let files = files(dir).map_err(|e| BookError::Folder(format!("{}: {e}", dir.display())))?;
    let hidden = |file: &PathBuf| {
        let name = file.file_name().unwrap_or_default();
        name.as_encoded_bytes().starts_with(b".")
    };
    let shown = files.iter().filter(|file| !hidden(file));
    let endings = shown.map(|file| ending(file));
    Ok(endings
        .filter(|kind| OTHER_FORMATS.contains(&kind.as_str()))
        .collect())
}

/// In small letters; empty if there is none.
fn ending(file: &Path) -> String {
    let ending = file.extension();
    let ending = ending.map(|ending| ending.to_string_lossy().to_ascii_lowercase());
    ending.unwrap_or_default()
}

/// `kinds` are the endings of the files, one for each.
fn in_other_formats(kinds: &[String]) -> Option<Problem> {
    let named: BTreeSet<String> = kinds.iter().map(|kind| format!(".{kind}")).collect();
    let named = named.into_iter().collect::<Vec<_>>().join(", ");
    let told = match kinds.len() {
        0 => return None,
        1 => format!("1 Bild oder Video in einem anderen Format fehlt im Buch ({named})"),
        n => format!("{n} Bilder oder Videos in anderen Formaten fehlen im Buch ({named})"),
    };
    Some(Problem::Other(told))
}

/// The files of a folder in the order of their paths.
fn files(dir: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_file() {
            files.push(path);
        }
    }
    files.sort();
    Ok(files)
}

/// The name of the folder, also if it is given as "." or "..".
fn title(dir: &Path) -> Option<String> {
    let name = |path: &Path| Some(path.file_name()?.to_string_lossy().into_owned());
    name(dir).or_else(|| name(&dir.canonicalize().ok()?))
}

fn id(key: &[u8]) -> Uuid {
    Uuid::new_v5(&Uuid::NAMESPACE_OID, key)
}

/// The tracks of a GPX file that have points; if there is none, why, in German.
fn read_tracks(file: &Path) -> Result<Vec<Track>, String> {
    let unreadable = |why: String| format!("Diese GPX-Datei lässt sich nicht lesen ({why})");
    let xml = std::fs::read_to_string(file).map_err(|e| unreadable(e.to_string()))?;
    let document = parse_gpx(&xml).map_err(|e| unreadable(e.to_string()))?;
    let mut tracks = document.tracks;
    tracks.retain(|t| t.segments.iter().any(|s| !s.points.is_empty()));
    if tracks.is_empty() {
        return Err("In dieser GPX-Datei ist kein Track".to_owned());
    }
    for track in &mut tracks {
        track.name = track.name.take().or_else(|| document.name.clone());
    }
    Ok(tracks)
}

fn tour(id: Uuid, track: Track, offsets: &[(LocalTime, i32)], zone: &dyn Fn(i64) -> i32) -> Tour {
    Tour {
        id,
        name: track.name.clone(),
        activity: track.activity.unwrap_or(Activity::Other),
        stats: compute_section_stats(&track, StatsParams::for_activity).0,
        offset_min: offset_of(&track, offsets, zone),
        track,
    }
}

/// A track is in the zone of the first photo that was taken on one of its days
/// and says its offset, else in that of the computer. `offsets` are what the
/// photos say, in the order of time.
pub(crate) fn offset_of(
    track: &Track,
    offsets: &[(LocalTime, i32)],
    zone: &dyn Fn(i64) -> i32,
) -> i32 {
    let times = || {
        track
            .segments
            .iter()
            .flat_map(|s| &s.points)
            .filter_map(|p| p.time_ms)
    };
    let of_a_photo = offsets.iter().find(|(taken, offset)| {
        times().any(|ms| LocalTime::from_utc(ms, *offset).date() == taken.date())
    });
    match of_a_photo {
        Some((_, offset)) => *offset,
        // Nothing in a folder is in UTC but the times of tracks.
        None => times().min().map_or(0, zone),
    }
}

/// Midnight of the day a name begins with, as "2013-07-13 ridge.txt".
pub(crate) fn date_of_name(name: &str) -> Option<LocalTime> {
    let start = name.get(..10)?;
    let mut parts = start.split('-');
    let mut number = |digits: usize| {
        let part = parts.next()?;
        (part.len() == digits && part.bytes().all(|b| b.is_ascii_digit()))
            .then(|| part.parse::<u16>().ok())?
    };
    let (year, month, day) = (number(4)?, number(2)?, number(2)?);
    let month = Month::try_from(u8::try_from(month).ok()?).ok()?;
    let date = Date::from_calendar_date(i32::from(year), month, u8::try_from(day).ok()?).ok()?;
    let midnight = PrimitiveDateTime::new(date, Time::MIDNIGHT).assume_utc();
    Some(LocalTime(midnight.unix_timestamp() * 1000))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use core_track::Activity;

    use super::*;
    use crate::BookError;
    use crate::exif::tests::{jpeg, taken_fields};
    use crate::source::days;

    /// The computer is one hour ahead of UTC.
    fn zone(_: i64) -> i32 {
        60
    }

    fn photo(dir: &Path, name: &str, time: &str) {
        jpeg(dir, name, &taken_fields(time, None));
    }

    fn text(dir: &Path, name: &str, content: &str) {
        std::fs::write(dir.join(name), content).unwrap();
    }

    fn gpx(dir: &Path, name: &str, times: &[&str]) {
        let points: String = times
            .iter()
            .enumerate()
            .map(|(i, t)| {
                let lat = 10.0 + i as f64 * 0.001;
                format!(r#"<trkpt lat="{lat}" lon="20"><time>{t}</time></trkpt>"#)
            })
            .collect();
        text(
            dir,
            name,
            &format!(
                r#"<gpx version="1.1"><trk><name>Up</name><type>hiking</type><trkseg>{points}</trkseg></trk></gpx>"#
            ),
        );
    }

    fn german(problems: &[Problem]) -> Vec<String> {
        problems.iter().map(Problem::german).collect()
    }

    #[test]
    fn a_folder_becomes_days() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Summer");
        std::fs::create_dir(&root).unwrap();
        photo(&root, "c.jpg", "2013:07:15 09:00:00");
        photo(&root, "b.jpg", "2013:07:13 12:00:00");
        photo(&root, "a.jpg", "2013:07:13 15:00:00");
        text(&root, "2013-07-15 grat.txt", "  Windy on the ridge.\n");
        let source = from_folder(&root, &zone).unwrap();
        assert_eq!(source.title.as_deref(), Some("Summer"));
        let days = days(&source);
        assert_eq!(
            days.iter().map(|d| d.photos.len()).collect::<Vec<_>>(),
            [2, 1]
        );
        assert_eq!(
            days.iter()
                .map(|d| d.date.unwrap().to_string())
                .collect::<Vec<_>>(),
            ["2013-07-13", "2013-07-15"]
        );
        // By time, not by name.
        assert!(days[0].photos[0].file.ends_with("b.jpg"));
        assert_eq!(days[0].notes.len(), 0);
        assert_eq!(days[1].notes.len(), 1);
        assert_eq!(days[1].notes[0].text, "Windy on the ridge.");
    }

    #[test]
    fn a_note_without_a_date_belongs_to_the_first_day() {
        let dir = tempfile::tempdir().unwrap();
        photo(dir.path(), "a.jpg", "2013:07:13 12:00:00");
        photo(dir.path(), "b.jpg", "2013:07:15 12:00:00");
        text(dir.path(), "packing.txt", "Take a hat.");
        text(dir.path(), "2013-13-40.txt", "No such day.");
        text(dir.path(), "empty.txt", " \n");
        let source = from_folder(dir.path(), &zone).unwrap();
        let days = days(&source);
        assert_eq!(days[0].notes.len(), 2);
        assert_eq!(days[1].notes.len(), 0);
        assert!(source.notes.iter().all(|n| n.taken.is_none()));
    }

    #[test]
    fn photos_without_any_time_are_one_undated_day() {
        let dir = tempfile::tempdir().unwrap();
        jpeg(dir.path(), "a.jpg", &[]);
        // Not an image at all, but it has the name of one.
        text(dir.path(), "b.png", "not a picture");
        let source = from_folder(dir.path(), &zone).unwrap();
        let days = days(&source);
        assert_eq!(days.len(), 1);
        assert_eq!(days[0].date, None);
        assert_eq!(days[0].photos.len(), 2);
    }

    #[test]
    fn a_photo_without_a_time_joins_the_first_day() {
        let dir = tempfile::tempdir().unwrap();
        jpeg(dir.path(), "a.jpg", &[]);
        photo(dir.path(), "b.jpg", "2013:07:13 12:00:00");
        photo(dir.path(), "c.jpg", "2013:07:15 12:00:00");
        let source = from_folder(dir.path(), &zone).unwrap();
        let days = days(&source);
        assert_eq!(days[0].photos.len(), 2);
        assert!(days[0].photos.iter().any(|p| p.taken.is_none()));
        assert_eq!(days[1].photos.len(), 1);
    }

    #[test]
    fn hidden_files_other_types_and_folders_are_left_out() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["a.JPG", "b.Jpeg", "c.HEIC", "d.heif", "e.webp", "f.png"] {
            text(dir.path(), name, "");
        }
        for name in [".hidden.jpg", ".film.mp4", "jpg", "list.md"] {
            text(dir.path(), name, "");
        }
        std::fs::create_dir(dir.path().join("sub.jpg")).unwrap();
        photo(
            &dir.path().join("sub.jpg"),
            "inside.jpg",
            "2013:07:13 12:00:00",
        );
        let source = from_folder(dir.path(), &zone).unwrap();
        assert_eq!(source.photos.len(), 6);
        assert!(source.problems.is_empty());
        assert!(other_formats(dir.path()).unwrap().is_empty());
    }

    #[test]
    fn pictures_and_videos_of_other_formats_are_counted() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["a.jpg", "list.md", "b.MOV"] {
            text(dir.path(), name, "");
        }
        let problems = || german(&from_folder(dir.path(), &zone).unwrap().problems);
        assert_eq!(
            problems(),
            ["1 Bild oder Video in einem anderen Format fehlt im Buch (.mov)"]
        );
        for name in ["c.mov", "d.dng", "e.tiff", "f.avif"] {
            text(dir.path(), name, "");
        }
        assert_eq!(
            problems(),
            ["5 Bilder oder Videos in anderen Formaten fehlen im Buch (.avif, .dng, .mov, .tiff)"]
        );
        let endings = other_formats(dir.path()).unwrap();
        assert_eq!(endings, ["mov", "mov", "dng", "tiff", "avif"]);
    }

    #[test]
    fn a_folder_with_other_formats_only_says_so() {
        let dir = tempfile::tempdir().unwrap();
        text(dir.path(), "a.dng", "");
        let error = from_folder(dir.path(), &zone).unwrap_err();
        assert!(matches!(&error, BookError::NoContent(problems) if problems.len() == 1));
    }

    #[test]
    fn the_same_folder_gives_the_same_ids() {
        let dir = tempfile::tempdir().unwrap();
        photo(dir.path(), "a.jpg", "2013:07:13 12:00:00");
        photo(dir.path(), "b.jpg", "2013:07:13 12:00:00");
        gpx(dir.path(), "a.gpx", &["2013-07-13T08:00:00Z"]);
        let ids = || {
            let source = from_folder(dir.path(), &zone).unwrap();
            let mut ids: Vec<_> = source.photos.iter().map(|p| p.id).collect();
            ids.extend(source.tours.iter().map(|t| t.id));
            ids
        };
        let first = ids();
        assert_eq!(first, ids());
        assert_eq!(first.len(), 3);
        assert!(first[0] != first[1] && first[0] != first[2] && first[1] != first[2]);
    }

    #[test]
    fn a_gpx_file_becomes_a_tour_in_the_zone_of_the_photos() {
        let dir = tempfile::tempdir().unwrap();
        // The photo of the other day is elsewhere and says nothing of this one.
        jpeg(
            dir.path(),
            "a.jpg",
            &taken_fields("2013:07:01 10:00:00", Some("-03:00")),
        );
        jpeg(
            dir.path(),
            "b.jpg",
            &taken_fields("2013:07:13 05:00:00", Some("+07:00")),
        );
        // The 12th in UTC, the 13th seven hours ahead.
        gpx(
            dir.path(),
            "walk.gpx",
            &["2013-07-12T20:00:00Z", "2013-07-12T21:00:00Z"],
        );
        let source = from_folder(dir.path(), &zone).unwrap();
        assert_eq!(source.tours.len(), 1);
        let tour = &source.tours[0];
        assert_eq!(tour.offset_min, 420);
        assert_eq!(tour.name.as_deref(), Some("Up"));
        assert_eq!(tour.activity, Activity::Hike);
        assert!(tour.stats.distance_m > 50.0);
    }

    #[test]
    fn a_tour_without_such_a_photo_is_in_the_zone_of_the_computer() {
        let dir = tempfile::tempdir().unwrap();
        photo(dir.path(), "a.jpg", "2013:07:13 15:00:00");
        // The later point first: the first time is the earliest.
        gpx(
            dir.path(),
            "walk.gpx",
            &["2013-07-13T02:00:00Z", "2013-07-13T01:00:00Z"],
        );
        let zone = |ms: i64| {
            // 2013-07-13 01:00:00 UTC
            assert_eq!(ms, 1_373_677_200_000);
            60
        };
        let source = from_folder(dir.path(), &zone).unwrap();
        assert_eq!(source.tours[0].offset_min, 60);
    }

    #[test]
    fn each_track_of_a_gpx_file_is_a_tour() {
        let dir = tempfile::tempdir().unwrap();
        let track = |name: &str, day: u8| {
            format!(
                r#"<trk><name>{name}</name><trkseg><trkpt lat="10" lon="20"><time>2013-07-{day}T08:00:00Z</time></trkpt></trkseg></trk>"#
            )
        };
        let both = format!(
            r#"<gpx version="1.1">{}{}</gpx>"#,
            track("One", 13),
            track("Two", 14)
        );
        text(dir.path(), "both.gpx", &both);
        let read = || from_folder(dir.path(), &zone).unwrap().tours;
        let tours = read();
        assert_eq!(
            tours
                .iter()
                .map(|t| t.name.as_deref().unwrap())
                .collect::<Vec<_>>(),
            ["One", "Two"]
        );
        assert_ne!(tours[0].id, tours[1].id);
        let ids: Vec<_> = read().iter().map(|t| t.id).collect();
        assert_eq!(ids, [tours[0].id, tours[1].id]);
    }

    #[test]
    fn a_tour_without_times_belongs_to_the_first_day() {
        let dir = tempfile::tempdir().unwrap();
        photo(dir.path(), "a.jpg", "2013:07:13 12:00:00");
        photo(dir.path(), "b.jpg", "2013:07:15 12:00:00");
        text(
            dir.path(),
            "plan.gpx",
            r#"<gpx version="1.1"><trk><trkseg><trkpt lat="10" lon="20"/></trkseg></trk></gpx>"#,
        );
        let source = from_folder(dir.path(), &zone).unwrap();
        assert_eq!(source.tours[0].activity, Activity::Other);
        let days = days(&source);
        assert_eq!(days[0].tours, [source.tours[0].id]);
        assert!(days[1].tours.is_empty());
    }

    #[test]
    fn a_broken_gpx_file_is_a_problem_not_an_error() {
        let dir = tempfile::tempdir().unwrap();
        jpeg(dir.path(), "a.jpg", &[]);
        text(dir.path(), "broken.gpx", "<gpx><trk>");
        let source = from_folder(dir.path(), &zone).unwrap();
        assert_eq!(source.problems.len(), 1);
        let told = source.problems[0].german();
        let start = "broken.gpx: Diese GPX-Datei lässt sich nicht lesen (";
        assert!(told.starts_with(start), "{told}");
        assert_eq!(source.photos.len(), 1);
        assert!(source.tours.is_empty());
    }

    #[test]
    fn a_gpx_file_without_a_track_and_an_unreadable_note_are_problems() {
        let dir = tempfile::tempdir().unwrap();
        jpeg(dir.path(), "a.jpg", &[]);
        text(
            dir.path(),
            "points.gpx",
            r#"<gpx version="1.1"><wpt lat="10" lon="20"/></gpx>"#,
        );
        std::fs::write(dir.path().join("latin.txt"), [0xE4, 0x20]).unwrap();
        let source = from_folder(dir.path(), &zone).unwrap();
        let told = german(&source.problems);
        assert_eq!(told.len(), 2);
        let start = "latin.txt: Diese Notiz lässt sich nicht lesen (";
        assert!(told[0].starts_with(start), "{told:?}");
        assert_eq!(told[1], "points.gpx: In dieser GPX-Datei ist kein Track");
        assert!(source.notes.is_empty());
    }

    #[test]
    fn an_empty_folder_has_no_content() {
        let dir = tempfile::tempdir().unwrap();
        let empty = from_folder(dir.path(), &zone).unwrap_err();
        assert!(matches!(&empty, BookError::NoContent(problems) if problems.is_empty()));
        assert_eq!(
            empty.to_string(),
            "there are no tracks, photos or notes for a book"
        );
        assert!(matches!(
            from_folder(&dir.path().join("missing"), &zone),
            Err(BookError::Folder(_))
        ));
    }

    #[test]
    fn a_folder_with_nothing_readable_says_why() {
        let dir = tempfile::tempdir().unwrap();
        text(dir.path(), "broken.gpx", "<gpx><trk>");
        let error = from_folder(dir.path(), &zone).unwrap_err();
        let BookError::NoContent(problems) = &error else {
            panic!("{error}");
        };
        assert_eq!(problems.len(), 1);
        assert!(problems[0].german().starts_with("broken.gpx: "));
        assert_eq!(
            error.to_string(),
            format!(
                "there are no tracks, photos or notes for a book: {}",
                problems[0].german()
            )
        );
    }

    #[test]
    fn a_tour_over_midnight_is_on_both_days() {
        let dir = tempfile::tempdir().unwrap();
        // 23:30 to 00:30 on the clock of the computer.
        gpx(
            dir.path(),
            "night.gpx",
            &["2013-07-13T22:30:00Z", "2013-07-13T23:30:00Z"],
        );
        let source = from_folder(dir.path(), &zone).unwrap();
        let tour = source.tours[0].id;
        let days = days(&source);
        assert_eq!(days.len(), 2);
        assert!(days.iter().all(|d| d.tours == [tour]));
    }
}
