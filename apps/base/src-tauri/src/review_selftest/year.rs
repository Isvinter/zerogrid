//! The invented year of the self-test of the reviews: its tours, the drawn photos in its
//! folders, and what the played model says of them.

use std::fs;
use std::io;
use std::path::Path;
use std::thread;

use core_app::App;
use core_track::Activity;
use image::{ImageResult, Rgb};
use ollama_model::server::{Reply, says};
use serde_json::{Value, json};
use time::{Date, Month};

use super::YearTour;
use crate::people_selftest::{Drawn, EMMA, OMA, paint};
use crate::photo_selftest::{Shown, add_photo};
use crate::tour_check_selftest::{Plan, make_tour};

/// All of it is of this year.
pub(super) const YEAR: i32 = 2024;
/// The numbers of the photos begin here: those below are of other self-tests.
const FIRST: u8 = 110;
/// That of the tour with photos.
const ON_TOUR: [u8; 4] = [201, 202, 203, 204];
/// Nobody knows the time of a photo in the folders, so those of a day are no series.
const OUTDOORS: u8 = 3;
const FAMILY: u8 = 1;

/// What the folders have: where, how many photos on each of these days (month, day), and
/// what is on them.
type Days = (&'static str, u8, &'static [(u8, u8)], Shown);
const MOUNTAINS: &str = "Berge";
const AT_HOME: &str = "Familie";
pub(super) const FOLDERS: [&str; 2] = [MOUNTAINS, AT_HOME];
const CAKE: Shown = (
    "Menschen",
    2,
    &["Kuchen", "Tisch"],
    "Zwei Menschen an einem Tisch.",
);
const DAYS: [Days; 9] = [
    // Four days in a row: a journey.
    (
        MOUNTAINS,
        OUTDOORS,
        &[(2, 10), (2, 11), (2, 12), (2, 13)],
        ("Landschaft", 0, &["Ski", "Schnee"], "Spuren im Schnee."),
    ),
    // Twice days by bike, too far apart for one chapter.
    (
        MOUNTAINS,
        OUTDOORS,
        &[(4, 7), (4, 14), (4, 28)],
        ("Detail", 0, &["Fahrrad", "Zaun"], "Ein Fahrrad am Zaun."),
    ),
    (
        MOUNTAINS,
        OUTDOORS,
        &[(8, 4), (8, 18), (9, 1)],
        (
            "Detail",
            0,
            &["Fahrrad", "Brunnen"],
            "Ein Fahrrad am Brunnen.",
        ),
    ),
    // With the tour between them.
    (
        MOUNTAINS,
        OUTDOORS,
        &[(6, 8), (6, 29)],
        (
            "Landschaft",
            0,
            &["Gipfel", "Wolke"],
            "Ein Gipfel in den Wolken.",
        ),
    ),
    (
        MOUNTAINS,
        OUTDOORS,
        &[(9, 14), (9, 21), (9, 28)],
        ("Detail", 0, &["Kletterseil", "Fels"], "Ein Seil am Fels."),
    ),
    // Alone: no chapter.
    (
        MOUNTAINS,
        OUTDOORS,
        &[(10, 19)],
        ("Detail", 0, &["Zelt", "Lampe"], "Ein Zelt mit einer Lampe."),
    ),
    // Enough for a month, and too few for one.
    (
        AT_HOME,
        FAMILY,
        &[(3, 3), (3, 9), (3, 15), (3, 21), (3, 27)],
        CAKE,
    ),
    (AT_HOME, FAMILY, &[(5, 4), (5, 18)], CAKE),
    (
        AT_HOME,
        FAMILY,
        &[(12, 6), (12, 13), (12, 20), (12, 24), (12, 26)],
        CAKE,
    ),
];

/// The tours, and when they begin. The page knows them by their names.
const SEA: &str = "Seeweg";
const TOURS: [(Plan, (u8, u8)); 6] = [
    ((SEA, Activity::Hike, &[(5.0, 60)]), (6, 15)),
    (("Uferweg", Activity::Hike, &[(4.0, 50)]), (7, 6)),
    (("Moosweg", Activity::Hike, &[(5.0, 45)]), (7, 20)),
    (("Quellweg", Activity::Hike, &[(4.0, 45)]), (11, 2)),
    // To be deleted.
    (("Waldweg", Activity::Hike, &[(5.0, 40)]), (11, 9)),
    // By bike: it is left out until that is settled.
    (("Feldrunde", Activity::Hike, &[(22.0, 30)]), (11, 16)),
];
const ON_SEA: Shown = (
    "Landschaft",
    0,
    &["See", "Ufer"],
    "Ein See mit flachem Ufer.",
);

/// What is behind the faces: nothing the finder takes for one, but colours for a page.
const TINTS: [[u8; 3]; 5] = [
    [40, 70, 130],
    [130, 50, 70],
    [50, 110, 80],
    [90, 50, 120],
    [30, 100, 110],
];

/// A photo of a folder.
struct Photo {
    number: u8,
    folder: &'static str,
    /// Tells the day, and nothing else does.
    name: String,
    shown: Shown,
}

fn in_folders() -> impl Iterator<Item = Photo> {
    let one_by_one = DAYS.into_iter().flat_map(|(folder, count, days, shown)| {
        let photos = days
            .iter()
            .flat_map(move |day| (0..count).map(move |_| *day));
        photos.map(move |day| (folder, day, shown))
    });
    (FIRST..)
        .zip(one_by_one)
        .map(|(number, (folder, (month, day), shown))| Photo {
            number,
            folder,
            name: format!("IMG-{YEAR}{month:02}{day:02}-WA{number:04}.jpg"),
            shown,
        })
}

/// What the played Ollama says of a photo of this self-test.
pub(crate) fn shown_on(number: u8) -> Option<Shown> {
    if ON_TOUR.contains(&number) {
        return Some(ON_SEA);
    }
    let photo = in_folders().find(|photo| photo.number == number)?;
    Some(photo.shown)
}

/// Emma is on most photos of the family, Oma on two of four.
fn faces_on(number: u8) -> Vec<Drawn> {
    let is_of_family = |photo: Photo| photo.number == number && photo.folder == AT_HOME;
    // Up to there they are much alike.
    let which = number % 7;
    match number % 4 {
        _ if !in_folders().any(is_of_family) => Vec::new(),
        0 => vec![(OMA, which)],
        1 => vec![(EMMA, which), (OMA, which)],
        _ => vec![(EMMA, which)],
    }
}

/// How many photos are in the folders.
pub(super) fn photos() -> usize {
    in_folders().count()
}

/// How many of them show Emma, and how many Oma.
pub(super) fn with_emma_and_oma() -> [usize; 2] {
    [EMMA, OMA].map(|who| {
        let has = |photo: &Photo| faces_on(photo.number).iter().any(|face| face.0 == who);
        in_folders().filter(has).count()
    })
}

/// What the played model writes of a chapter with this word in its keywords. The order
/// itself must not have the word.
pub(super) const TEXTS: [(&str, &str); 2] = [
    ("Murmeltier", "Ein Murmeltier stand am Weg."),
    ("Kreide", "Die Kreide war schnell leer."),
];

/// What only a review asks the model: a text for a chapter, and whether a sentence rests
/// on the facts. `None`: it is asked for something else.
pub(crate) fn for_a_review(body: &Value) -> Option<Reply> {
    if body["response_format"]["json_schema"]["schema"]["properties"]["steht_da"].is_object() {
        let stands = json!({"fehler": "", "fehlt": "", "steht_da": true});
        return Some(says(&stands.to_string()).into());
    }
    let order = body["messages"].to_string();
    if !order.contains("ein Kapitel in einem gedruckten Jahresbuch") {
        return None;
    }
    let told = TEXTS.iter().find(|(word, _)| order.contains(word));
    Some(says(told.map_or("", |(_, text)| text)).into())
}

/// 9:00 UTC: the same day in all of Europe.
fn morning((month, day): (u8, u8)) -> Result<i64, String> {
    let month = Month::try_from(month).map_err(|e| e.to_string())?;
    let date = Date::from_calendar_date(YEAR, month, day).map_err(|e| e.to_string())?;
    let time = date.midnight().assume_utc() + time::Duration::hours(9);
    Ok(time.unix_timestamp() * 1000)
}

pub(super) fn make_tours(app: &App) -> Result<Vec<YearTour>, String> {
    let tours = TOURS.into_iter().map(|(plan, day)| {
        let (name, begin_ms) = (plan.0, morning(day)?);
        let id = make_tour(app, plan, begin_ms)?;
        let numbers = if name == SEA { &ON_TOUR[..] } else { &[] };
        for (time_ms, number) in (begin_ms..).step_by(600_000).zip(numbers) {
            add_photo(app, id, *number, time_ms, draw)?;
        }
        let photos = numbers.len();
        Ok(YearTour { id, name, photos })
    });
    tours.collect()
}

pub(super) fn make_folders(place: &Path) -> io::Result<()> {
    for folder in FOLDERS {
        fs::create_dir_all(place.join(folder))?;
    }
    // They are large, and slow to draw in a debug build.
    thread::scope(|scope| {
        let draws: Vec<_> = in_folders()
            .map(
                |Photo {
                     number,
                     folder,
                     name,
                     ..
                 }| {
                    scope.spawn(move || draw(number, &place.join(folder).join(name)))
                },
            )
            .collect();
        for one in draws {
            let drawn = one.join().map_err(|_| io::Error::other("not drawn"))?;
            drawn.map_err(io::Error::other)?;
        }
        Ok(())
    })
}

fn draw(number: u8, file: &Path) -> ImageResult<()> {
    // Some of them upright.
    let (width, height) = match number % 5 {
        2 => (800, 1200),
        _ => (1200, 800),
    };
    let side = width.min(height) / 5;
    let places = (0..).map(|at| [side * (1 + 2 * at), side, side * 4 / 5, side]);
    let faces: Vec<_> = faces_on(number).into_iter().zip(places).collect();
    let tint = TINTS[usize::from(number) % TINTS.len()];
    let mut photo = paint(number, (width, height), Rgb(tint), &faces);
    for (x, y, pixel) in photo.enumerate_pixels_mut() {
        // Above and below the faces and the stripes.
        let [column, row] = [x * 9 / width, y * 8 / height];
        if row == 0 || row >= 5 {
            *pixel = Rgb([grey(number, column, row); 3]);
        }
    }
    photo.save(file)
}

/// Other fields on each photo: of two that look alike a book takes only one.
fn grey(number: u8, column: u32, row: u32) -> u8 {
    let place = u32::from(number) << 16 | row << 8 | column;
    let mixed = place.wrapping_mul(0x9E37_79B1);
    let mixed = (mixed ^ mixed >> 15).wrapping_mul(0x85EB_CA77);
    mixed.to_be_bytes()[0]
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn every_photo_has_a_number_and_a_name_of_its_own() {
        let photos: Vec<Photo> = in_folders().collect();
        let count: usize = DAYS
            .iter()
            .map(|day| usize::from(day.1) * day.2.len())
            .sum();
        assert_eq!(photos.len(), count);
        let names: HashSet<&str> = photos.iter().map(|photo| &*photo.name).collect();
        assert_eq!(names.len(), count);
        assert!(photos.iter().all(|photo| !ON_TOUR.contains(&photo.number)));
        // The page names them by how many photos they are on.
        let [emma, oma] = with_emma_and_oma();
        assert!(emma > oma && oma > 0);
    }

    #[test]
    fn the_model_tells_of_a_word_in_the_keywords() {
        let asked = |words: &str| {
            let order = format!("das ein Kapitel in einem gedruckten Jahresbuch {words}");
            json!({"messages": [{"role": "user", "content": order}]})
        };
        let said = |body| for_a_review(&body).is_some();
        assert!(said(asked(TEXTS[0].0)) && said(asked("")));
        assert!(!said(json!({"messages": []})));
        let form = json!({"json_schema": {"schema": {"properties": {"steht_da": {}}}}});
        assert!(said(json!({"response_format": form})));
    }
}
