//! Tours stored by the apps as the source of a book.

use std::collections::{BTreeSet, HashMap};

use core_app::{App, AppError, MediaDetail, MediaKind, MediaSource, PhotoRange};
use core_track::{Activity, StatsParams, compute_section_stats};
use picture_tools::metadata::read_exif;
use time::Date;
use uuid::Uuid;

use crate::BookError;
use crate::describe::is_no_photo;
use crate::exif::{Taken, place, taken};
use crate::folder::offset_of;
use crate::source::{Note, Photo, Problem, Source, Tour};
use crate::when::LocalTime;

/// Reads the tours `ids` with their photos and notes; a flight among them is an
/// error. A photo that is none for a book by its words is left out, and so is one taken on a
/// day its tour has no point on, unless `other_days`. `zone` gives the computer's offset in
/// minutes at a UTC time.
pub fn from_tours(
    app: &App,
    ids: &[Uuid],
    other_days: bool,
    zone: &dyn Fn(i64) -> i32,
) -> Result<Source, BookError> {
    let mut source = Source::default();
    let mut left_out = LeftOut::default();
    for &id in ids {
        // Named twice, it is in the book once.
        if source.tours.iter().all(|t| t.id != id) {
            read_tour(app, id, other_days, zone, &mut source, &mut left_out)?;
        }
    }
    if source.tours.is_empty() {
        return Err(BookError::NoContent(source.problems));
    }
    source.problems.extend(left_out.problems());
    // A stored source has no files, but the days it is read back with are the
    // same: photos of one time stay in this order.
    source.photos.sort_by(|a, b| a.file.cmp(&b.file));
    Ok(source)
}

/// How much of the tours is not in the source.
#[derive(Default)]
struct LeftOut {
    missing: usize,
    unsuitable: usize,
    other_days: usize,
    voice: usize,
}

impl LeftOut {
    fn problems(&self) -> impl Iterator<Item = Problem> {
        [
            Problem::MissingFiles(self.missing),
            Problem::Unsuitable(self.unsuitable),
            Problem::OtherDays(self.other_days),
            Problem::NoTranscript(self.voice),
        ]
        .into_iter()
        .zip([self.missing, self.unsuitable, self.other_days, self.voice])
        .filter_map(|(problem, n)| (n > 0).then_some(problem))
    }
}

fn read_tour(
    app: &App,
    id: Uuid,
    other_days: bool,
    zone: &dyn Fn(i64) -> i32,
    source: &mut Source,
    left_out: &mut LeftOut,
) -> Result<(), BookError> {
    let failed = |e: AppError| BookError::Tour(e.to_string());
    let detail = app.track_detail(id).map_err(failed)?;
    let record = detail.record;
    if record.activity == Activity::Flight {
        return Err(BookError::Flight(record.name.unwrap_or_default()));
    }
    let track = app.track_points(id).map_err(failed)?;
    if !detail.points_here {
        let name = record.name.as_deref().unwrap_or("Tour ohne Namen");
        source.problems.push(Problem::NoTrack(name.to_owned()));
    }

    let labels = app.photos_within(PhotoRange::Tours(&[id]));
    let labels = labels.map_err(failed)?.into_iter();
    let words: HashMap<Uuid, Vec<String>> = labels
        .filter_map(|photo| Some((photo.media, photo.label?.words)))
        .collect();
    let mut photos = Vec::new();
    for medium in &detail.media {
        if medium.record.kind != MediaKind::Photo {
            continue;
        }
        if let Some(words) = words.get(&medium.record.id) {
            if is_no_photo(words) {
                left_out.unsuitable += 1;
                continue;
            }
            source.checked.insert(medium.record.id);
        }
        match app.media_path(medium.record.id).filter(|f| f.is_file()) {
            Some(file) => {
                let found = read_exif(&file);
                photos.push((&medium.record, file, taken(&found), place(&found)));
            }
            None => left_out.missing += 1,
        }
    }
    let mut offsets: Vec<(LocalTime, i32)> = photos
        .iter()
        .filter_map(|(_, _, taken, _)| Some((taken.as_ref()?.local, taken.as_ref()?.offset_min?)))
        .collect();
    offsets.sort_by_key(|(time, _)| *time);
    let mut points = track.segments.iter().flat_map(|s| &s.points);
    let offset_min = if points.any(|p| p.time_ms.is_some()) {
        offset_of(&track, &offsets, zone)
    } else if let Some((_, offset)) = offsets.first() {
        *offset
    } else {
        // The stored times of photos and notes are in UTC all the same.
        let stored = detail.media.iter().filter_map(|m| m.record.time_ms).min();
        stored.or(record.started_at_ms).map_or(0, zone)
    };
    // As recorded, like the days and the profile: the terrain model has others.
    let stats = record
        .stats
        .unwrap_or_else(|| compute_section_stats(&track, StatsParams::for_activity).0);
    let tour = Tour {
        id,
        name: record.name,
        activity: record.activity,
        track,
        stats,
        offset_min,
    };
    // None if the track has no times.
    let days: BTreeSet<Date> = tour.times().map(LocalTime::date).collect();

    for (medium, file, in_file, place) in photos {
        let in_file = in_file.map(|Taken { local, .. }| local);
        let stored = medium.time_ms.map(|ms| LocalTime::from_utc(ms, offset_min));
        // For an imported photo without a time, Base stores the start of the tour.
        let taken = match medium.source {
            MediaSource::Camera => stored.or(in_file),
            _ => in_file,
        };
        let elsewhere = taken.is_some_and(|t| !days.is_empty() && !days.contains(&t.date()));
        if elsewhere && !other_days {
            left_out.other_days += 1;
            continue;
        }
        source.photos.push(Photo {
            id: medium.id,
            file,
            tour: Some(id),
            taken,
            place: medium.lon.zip(medium.lat).map(<[f64; 2]>::from).or(place),
        });
    }
    for MediaDetail { record: medium, .. } in &detail.media {
        let text = medium.text.as_deref().unwrap_or_default().trim();
        match medium.kind {
            MediaKind::Photo => {}
            MediaKind::Voice if text.is_empty() => left_out.voice += 1,
            MediaKind::Text if text.is_empty() => {}
            MediaKind::Voice | MediaKind::Text => source.notes.push(Note {
                taken: medium.time_ms.map(|ms| LocalTime::from_utc(ms, offset_min)),
                tour: Some(id),
                text: text.to_owned(),
            }),
        }
    }
    source.tours.push(tour);
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::Arc;

    use core_app::{
        AppListener, FlightImport, FlightMode, MediaInput, MediaKind, MediaSource, PhotoLabel,
        RecordingStatus,
    };
    use core_location::{Fix, SourceStatus};
    use core_track::Activity;

    use super::*;
    use crate::exif::tests::{jpeg, taken_fields};
    use crate::source::days;
    use crate::when::LocalTime;

    /// 2013-07-13 08:00:00 UTC
    const START: i64 = 1_373_702_400_000;
    const HOUR: i64 = 3_600_000;
    /// In the region of `fixtures/regions/mini`.
    const LAT: f64 = 47.571;
    const LON: f64 = 11.55;

    struct Quiet;
    impl AppListener for Quiet {
        fn on_position(&self, _: &Fix) {}
        fn on_recording(&self, _: &RecordingStatus) {}
        fn on_source_status(&self, _: &SourceStatus) {}
        fn on_error(&self, _: &str) {}
    }

    /// The computer is one hour ahead of UTC.
    fn zone(_: i64) -> i32 {
        60
    }

    fn open(dir: &Path) -> App {
        App::open(&dir.join("outdoor.sqlite"), Arc::new(Quiet)).unwrap()
    }

    /// A walk with a point at each of `times`, as in "2013-07-13T08:00:00Z".
    fn walk(app: &App, times: &[&str]) -> Uuid {
        let points: String = times
            .iter()
            .enumerate()
            .map(|(i, t)| {
                let lat = 10.0 + i as f64 * 0.01;
                format!(r#"<trkpt lat="{lat}" lon="20"><ele>500</ele><time>{t}</time></trkpt>"#)
            })
            .collect();
        import(app, &points)
    }

    fn import(app: &App, points: &str) -> Uuid {
        let xml = format!(
            r#"<gpx version="1.1"><trk><name>Up</name><type>hiking</type><trkseg>{points}</trkseg></trk></gpx>"#
        );
        app.import_gpx(&xml, None).unwrap()[0].id
    }

    fn morning(app: &App) -> Uuid {
        walk(app, &["2013-07-13T08:00:00Z", "2013-07-13T09:00:00Z"])
    }

    fn add(app: &App, tour: Uuid, input: MediaInput) -> Uuid {
        app.add_track_media(tour, None, input).unwrap().record.id
    }

    fn medium(kind: MediaKind, source: MediaSource) -> MediaInput {
        MediaInput {
            kind,
            source,
            file: None,
            text: None,
            time_ms: None,
            lat: None,
            lon: None,
        }
    }

    /// A photo whose file says `taken` and an offset, if given.
    fn photo(
        app: &App,
        tour: Uuid,
        source: MediaSource,
        name: &str,
        taken: Option<(&str, Option<&str>)>,
    ) -> Uuid {
        let fields = taken.map_or(Vec::new(), |(time, offset)| taken_fields(time, offset));
        jpeg(&app.media_dir(), name, &fields);
        let input = MediaInput {
            file: Some(format!("media/{name}")),
            ..medium(MediaKind::Photo, source)
        };
        add(app, tour, input)
    }

    fn library(app: &App, tour: Uuid, name: &str, taken: &str) -> Uuid {
        photo(app, tour, MediaSource::Library, name, Some((taken, None)))
    }

    #[test]
    fn a_tour_comes_with_its_points_its_values_and_its_name() {
        let dir = tempfile::tempdir().unwrap();
        let app = open(dir.path());
        let id = morning(&app);
        let source = from_tours(&app, &[id, id], false, &zone).unwrap();
        // Named twice, there once.
        assert_eq!(source.tours.len(), 1);
        let tour = &source.tours[0];
        assert_eq!((tour.id, tour.name.as_deref()), (id, Some("Up")));
        assert_eq!((tour.activity, tour.offset_min), (Activity::Hike, 60));
        assert_eq!(tour.track.segments[0].points[0].ele, Some(500.0));
        let stored = app.list_tracks().unwrap()[0].stats.clone().unwrap();
        assert!(stored.distance_m > 1000.0);
        assert_eq!(tour.stats, stored);
        assert!(source.problems.is_empty());
    }

    #[test]
    fn the_days_and_the_whole_tour_have_the_recorded_elevations() {
        let dir = tempfile::tempdir().unwrap();
        // With a terrain model that says something else.
        let model = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/regions/mini");
        let region = dir.path().join("regions/mini");
        std::fs::create_dir_all(&region).unwrap();
        for file in std::fs::read_dir(model).unwrap() {
            let file = file.unwrap();
            std::fs::copy(file.path(), region.join(file.file_name())).unwrap();
        }
        let app = open(dir.path());
        // Up from 500 to 900 m on one day, on to 1200 m on the next.
        let points: String = (0..=70i32)
            .map(|i| {
                let (day, minute, ele) = match i {
                    0..=40 => (13, i, 500 + (i - 5).clamp(0, 25) * 16),
                    _ => (14, i - 40, 900 + (i - 50).clamp(0, 10) * 30),
                };
                let lat = LAT + f64::from(i) * 0.0001;
                format!(
                    r#"<trkpt lat="{lat}" lon="{LON}"><ele>{ele}</ele><time>2013-07-{day}T08:{minute:02}:00Z</time></trkpt>"#
                )
            })
            .collect();
        let id = import(&app, &points);
        let detail = app.track_detail(id).unwrap();
        let recorded = detail.record.stats.unwrap();
        assert_ne!(detail.dem_stats.unwrap().ascent_m, recorded.ascent_m);

        let source = from_tours(&app, &[id], false, &zone).unwrap();
        assert_eq!(source.tours[0].stats, recorded);
        let book = crate::make(
            &source,
            &[],
            crate::Amount::Normal,
            &crate::Texts::default(),
        );
        let texts: Vec<&str> = book.days.iter().map(|d| d.text.shown().as_str()).collect();
        assert_eq!(texts.len(), 2);
        assert!(texts[0].contains(" 400 m Aufstieg"), "{texts:?}");
        assert!(texts[1].contains(" 300 m Aufstieg"), "{texts:?}");
        let rows = &book.routes[0].rows;
        assert!(
            rows.contains(&("Aufstieg".into(), "700 m".into())),
            "{rows:?}"
        );
        assert!(
            rows.contains(&("Höchster Punkt".into(), "1200 m".into())),
            "{rows:?}"
        );
    }

    #[test]
    fn a_photo_that_is_none_by_its_words_is_left_out() {
        let dir = tempfile::tempdir().unwrap();
        let app = open(dir.path());
        let tour = morning(&app);
        let photos = ["a.jpg", "b.jpg", "c.jpg", "d.jpg"]
            .map(|name| library(&app, tour, name, "2013:07:13 09:30:00"));
        for (photo, words) in photos.iter().zip([
            ["Mann", "Nacktheit"],
            ["Buchseite", "Text"],
            ["Hütte", "Wiese"],
        ]) {
            let label = PhotoLabel {
                kind: "people".into(),
                people: 1,
                words: words.map(str::to_owned).into(),
                sentence: String::new(),
                model: "m".into(),
                version: 1,
                made_at_ms: 0,
            };
            assert!(app.set_photo_label(*photo, &label).unwrap());
        }
        let source = from_tours(&app, &[tour], false, &zone).unwrap();
        let there: Vec<Uuid> = source.photos.iter().map(|photo| photo.id).collect();
        assert_eq!(there, photos[2..]);
        assert_eq!(source.problems, [Problem::Unsuitable(2)]);
        assert!(source.problems[0].german().starts_with("2 Fotos zeigen"));
        assert_eq!(source.checked, BTreeSet::from([photos[2]]));
    }

    #[test]
    fn an_imported_photo_without_a_time_has_none_in_the_book() {
        let dir = tempfile::tempdir().unwrap();
        let app = open(dir.path());
        let tour = morning(&app);
        let id = photo(&app, tour, MediaSource::Library, "a.jpg", None);
        // The stored time is the start of the tour.
        let stored = &app.track_detail(tour).unwrap().media[0].record;
        assert_eq!(stored.time_ms, Some(START));
        let source = from_tours(&app, &[tour], false, &zone).unwrap();
        assert_eq!(source.photos.len(), 1);
        assert_eq!(source.photos[0].taken, None);
        assert_eq!(source.photos[0].id, id);
        assert_eq!(source.photos[0].tour, Some(tour));
        assert_eq!(source.photos[0].file, app.media_dir().join("a.jpg"));
    }

    #[test]
    fn an_imported_photo_has_the_time_of_its_file() {
        let dir = tempfile::tempdir().unwrap();
        let app = open(dir.path());
        let tour = morning(&app);
        library(&app, tour, "a.jpg", "2013:07:13 09:30:00");
        let source = from_tours(&app, &[tour], false, &zone).unwrap();
        assert_eq!(source.photos[0].taken.unwrap().clock(), "09:30");
    }

    #[test]
    fn a_photo_taken_in_trail_keeps_its_time() {
        let dir = tempfile::tempdir().unwrap();
        let app = open(dir.path());
        let tour = morning(&app);
        jpeg(&app.media_dir(), "a.jpg", &[]);
        let input = MediaInput {
            file: Some("media/a.jpg".into()),
            time_ms: Some(START + HOUR / 2),
            lat: Some(10.0),
            lon: Some(20.0),
            ..medium(MediaKind::Photo, MediaSource::Camera)
        };
        add(&app, tour, input);
        let source = from_tours(&app, &[tour], false, &zone).unwrap();
        assert_eq!(
            source.photos[0].taken,
            Some(LocalTime::from_utc(START + HOUR / 2, 60))
        );
        assert_eq!(source.photos[0].place, Some([20.0, 10.0]));
    }

    /// A tour of a track that has places but no times.
    fn planned(app: &App) -> Uuid {
        import(
            app,
            r#"<trkpt lat="10" lon="20"/><trkpt lat="10.01" lon="20"/>"#,
        )
    }

    /// A photo taken in Trail, with a stored time only.
    fn camera(app: &App, tour: Uuid, name: &str, time_ms: i64) -> Uuid {
        jpeg(&app.media_dir(), name, &[]);
        let input = MediaInput {
            file: Some(format!("media/{name}")),
            time_ms: Some(time_ms),
            ..medium(MediaKind::Photo, MediaSource::Camera)
        };
        add(app, tour, input)
    }

    #[test]
    fn without_times_in_the_track_the_stored_times_are_in_the_zone_of_the_computer() {
        let dir = tempfile::tempdir().unwrap();
        let app = open(dir.path());
        let tour = planned(&app);
        camera(&app, tour, "a.jpg", START);
        // 22:30 UTC on the 13th, the 14th two hours ahead.
        let night = MediaInput {
            text: Some("Late.".into()),
            time_ms: Some(START + 14 * HOUR + HOUR / 2),
            ..medium(MediaKind::Text, MediaSource::Typed)
        };
        add(&app, tour, night);
        let zone = |ms: i64| {
            // The earliest stored time.
            assert_eq!(ms, START);
            120
        };
        let source = from_tours(&app, &[tour], false, &zone).unwrap();
        assert_eq!(source.tours[0].offset_min, 120);
        assert_eq!(source.photos[0].taken.unwrap().clock(), "10:00");
        assert_eq!(source.notes[0].taken.unwrap().clock(), "00:30");
        let days = days(&source);
        let dates: Vec<_> = days.iter().map(|d| d.date.unwrap().to_string()).collect();
        assert_eq!(dates, ["2013-07-13", "2013-07-14"]);
        assert_eq!((days[0].notes.len(), days[1].notes.len()), (0, 1));
    }

    #[test]
    fn without_times_in_the_track_the_first_photo_with_an_offset_gives_the_zone() {
        let dir = tempfile::tempdir().unwrap();
        let app = open(dir.path());
        let tour = planned(&app);
        camera(&app, tour, "a.jpg", START);
        // Added first, taken last.
        for (name, taken, offset) in [
            ("b.jpg", "2013:07:15 12:00:00", "-03:00"),
            ("c.jpg", "2013:07:14 12:00:00", "+07:00"),
        ] {
            let said = Some((taken, Some(offset)));
            photo(&app, tour, MediaSource::Library, name, said);
        }
        let source = from_tours(&app, &[tour], false, &zone).unwrap();
        assert_eq!(source.tours[0].offset_min, 420);
        let taken = source.photos.iter().find(|p| p.file.ends_with("a.jpg"));
        assert_eq!(taken.unwrap().taken.unwrap().clock(), "15:00");
    }

    #[test]
    fn photos_of_other_days_stay_out_unless_asked_for() {
        let dir = tempfile::tempdir().unwrap();
        let app = open(dir.path());
        let tour = morning(&app);
        library(&app, tour, "a.jpg", "2013:07:13 09:30:00");
        library(&app, tour, "b.jpg", "2013:07:12 09:30:00");
        library(&app, tour, "c.jpg", "2013:07:14 09:30:00");
        let source = |other_days| from_tours(&app, &[tour], other_days, &zone).unwrap();
        let count = |other_days| source(other_days).photos.len();
        assert_eq!(count(false), 1);
        assert_eq!(count(true), 3);
        assert_eq!(source(false).problems, [Problem::OtherDays(2)]);
        assert!(source(true).problems.is_empty());
        assert_eq!(days(&source(true)).len(), 3);
    }

    #[test]
    fn the_days_of_a_tour_are_those_on_the_spot() {
        let dir = tempfile::tempdir().unwrap();
        let app = open(dir.path());
        // The 12th in UTC, the 13th seven hours ahead.
        let tour = walk(&app, &["2013-07-12T20:00:00Z", "2013-07-12T21:00:00Z"]);
        let there = ("2013:07:13 03:30:00", Some("+07:00"));
        photo(&app, tour, MediaSource::Library, "a.jpg", Some(there));
        library(&app, tour, "b.jpg", "2013:07:12 21:30:00");
        let source = from_tours(&app, &[tour], false, &zone).unwrap();
        assert_eq!(source.tours[0].offset_min, 420);
        assert_eq!(source.photos.len(), 1);
        assert_eq!(source.photos[0].taken.unwrap().clock(), "03:30");
    }

    #[test]
    fn all_photos_of_a_tour_without_times_count() {
        let dir = tempfile::tempdir().unwrap();
        let app = open(dir.path());
        let tour = import(
            &app,
            r#"<trkpt lat="10" lon="20"/><trkpt lat="11" lon="20"/>"#,
        );
        library(&app, tour, "a.jpg", "2013:07:13 09:30:00");
        library(&app, tour, "b.jpg", "2014:07:13 09:30:00");
        let source = from_tours(&app, &[tour], false, &zone).unwrap();
        assert_eq!(source.photos.len(), 2);
        assert!(source.problems.is_empty());
    }

    /// Without the files, which are not stored, the order must not change.
    #[test]
    fn a_source_read_back_has_the_same_days() {
        let dir = tempfile::tempdir().unwrap();
        let app = open(dir.path());
        let tour = morning(&app);
        for name in ["c.jpg", "a.jpg", "b.jpg"] {
            library(&app, tour, name, "2013:07:13 09:30:00");
        }
        let source = from_tours(&app, &[tour], false, &zone).unwrap();
        let json = serde_json::to_string(&source).unwrap();
        let again: Source = serde_json::from_str(&json).unwrap();
        let ids = |source| -> Vec<Uuid> { days(source)[0].photos.iter().map(|p| p.id).collect() };
        assert_eq!(ids(&again), ids(&source));
    }

    #[test]
    fn a_flight_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let app = open(dir.path());
        let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/flights/gaggle.igc");
        let FlightImport::Imported { flight } =
            app.import_flight(&file, FlightMode::Default).unwrap()
        else {
            panic!("not imported");
        };
        let tour = morning(&app);
        for ids in [vec![flight], vec![tour, flight]] {
            let refused = from_tours(&app, &ids, false, &zone);
            assert!(matches!(refused, Err(BookError::Flight(_))), "{refused:?}");
        }
    }

    #[test]
    fn an_unknown_tour_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let app = open(dir.path());
        let unknown = from_tours(&app, &[Uuid::now_v7()], false, &zone);
        assert!(matches!(unknown, Err(BookError::Tour(_))));
        let none = from_tours(&app, &[], false, &zone);
        assert!(matches!(none, Err(BookError::NoContent(_))));
    }

    #[test]
    fn a_missing_photo_file_is_named() {
        let dir = tempfile::tempdir().unwrap();
        let app = open(dir.path());
        let tour = morning(&app);
        library(&app, tour, "a.jpg", "2013:07:13 09:30:00");
        library(&app, tour, "b.jpg", "2013:07:13 09:40:00");
        std::fs::remove_file(app.media_dir().join("a.jpg")).unwrap();
        let source = from_tours(&app, &[tour], false, &zone).unwrap();
        assert_eq!(source.photos.len(), 1);
        assert_eq!(source.problems, [Problem::MissingFiles(1)]);
        std::fs::remove_file(app.media_dir().join("b.jpg")).unwrap();
        let source = from_tours(&app, &[tour], false, &zone).unwrap();
        assert_eq!(source.problems, [Problem::MissingFiles(2)]);
    }

    #[test]
    fn notes_come_with_their_text_and_voice_without_one_is_counted() {
        let dir = tempfile::tempdir().unwrap();
        let app = open(dir.path());
        let tour = morning(&app);
        let typed = MediaInput {
            text: Some("  Windy on the ridge.\n".into()),
            time_ms: Some(START + HOUR),
            ..medium(MediaKind::Text, MediaSource::Typed)
        };
        add(&app, tour, typed);
        for (name, text) in [("a.m4a", Some("Steep.")), ("b.m4a", None)] {
            std::fs::write(app.media_dir().join(name), "sound").unwrap();
            let spoken = MediaInput {
                file: Some(format!("media/{name}")),
                text: text.map(str::to_owned),
                ..medium(MediaKind::Voice, MediaSource::Spoken)
            };
            add(&app, tour, spoken);
        }
        let source = from_tours(&app, &[tour], false, &zone).unwrap();
        let mut notes: Vec<_> = source
            .notes
            .iter()
            .map(|n| (n.text.as_str(), n.taken.unwrap().clock(), n.tour))
            .collect();
        notes.sort();
        assert_eq!(
            notes,
            [
                ("Steep.", "09:00".to_owned(), Some(tour)),
                ("Windy on the ridge.", "10:00".to_owned(), Some(tour)),
            ]
        );
        assert_eq!(source.problems, [Problem::NoTranscript(1)]);
    }
}
