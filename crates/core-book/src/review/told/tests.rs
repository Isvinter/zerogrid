use time::Date;

use super::testing::{Finished, finished, of_day};
use super::*;
use crate::review::testing::{at, date};

fn all(year: &Finished) -> Vec<Vec<[String; 3]>> {
    let chapters = 0..year.review.chapters.len();
    chapters.map(|chapter| year.strips(chapter)).collect()
}

/// Puts these photos on a page of the journey by bike and says what is below it then.
#[track_caller]
fn below(year: &mut Finished, page: usize, photos: &[Uuid]) -> [String; 3] {
    let on = &mut year.review.chapters[1].pages[page];
    on.photos = photos.iter().copied().map(Some).collect();
    year.strips(1).swap_remove(page)
}

#[track_caller]
fn assert_told(told: &[[String; 3]], expected: &[[&str; 3]]) {
    let told: Vec<[&str; 3]> = told
        .iter()
        .map(|strip| strip.each_ref().map(|part| &**part))
        .collect();
    assert_eq!(told, expected);
}

const PEAK: &str = "Kogel 3, 2.000 m";

#[test]
fn every_page_tells_of_its_own_photos() {
    let year = finished(ReviewKind::Mixed);
    let told = all(&year);
    // The tour of three days stands where all of them are.
    let skied = [
        ["10. – 12. Februar", "Dorf 10", "30 km · 900 Hm"],
        [
            "20. – 21. Februar",
            "Kogel 20, 2.000 m",
            "8 km · 1.050 Hm · 1 Flug, 0:30 h",
        ],
    ];
    assert_told(&told[0], &skied);
    let ridden = [
        ["3. August", PEAK, "30 km"],
        ["4. August", "Dorf 4", "40 km"],
        ["5. – 6. August", "Kogel 5, 2.000 m", "110 km"],
        ["6. August", "Kogel 6, 2.000 m", ""],
    ];
    assert_told(&told[1], &ridden);
    let of_month = told[2].iter().map(|[date, _, values]| (&**date, &**values));
    let expected = [
        ("2. September", ""),
        ("9. September", ""),
        ("16. September", ""),
    ];
    assert!(of_month.eq(expected));
}

#[test]
fn a_book_for_the_family_has_no_values() {
    let year = finished(ReviewKind::Family);
    assert!(year.told.chapters.iter().all(|c| c.recorded.is_empty()));
    let told = all(&year);
    assert!(
        told.iter()
            .flatten()
            .all(|[_, _, values]| values.is_empty())
    );
    assert_eq!(told[1][0][0], "3. August");
}

#[test]
fn the_values_go_with_the_photos() {
    let mut year = finished(ReviewKind::Outdoor);
    // That of the 4th comes to the page of the 3rd, and one of the 3rd takes its place.
    let first = below(&mut year, 0, &[of_day(8, 3, 1), of_day(8, 4, 2)]);
    assert_eq!(first, ["3. – 4. August", PEAK, "70 km"]);
    let second = below(&mut year, 1, &[of_day(8, 3, 2)]);
    assert_eq!(second, ["3. August", "Dorf 3", ""]);
    // An empty page has nothing to tell, and its rides go where they can.
    year.review.chapters[1].pages[0].photos = vec![None, None];
    assert_eq!(year.strips(1)[0], ["", "", ""]);
    assert_eq!(year.strips(1)[1], ["3. August", "Dorf 3", "30 km"]);
    // Without the last of its days the long tour is nowhere.
    year.review.chapters[0].pages[0].photos = vec![Some(of_day(2, 10, 2)), None];
    assert_eq!(year.strips(0)[0], ["10. Februar", "Dorf 10", ""]);
}

/// One the review does not know yet is of its day all the same.
#[test]
fn any_photo_of_a_day_is_listed() {
    let mut year = finished(ReviewKind::Outdoor);
    assert!(!year.review.photos.contains_key(&of_day(8, 3, 8)));
    let told = below(&mut year, 1, &[of_day(8, 3, 8)]);
    assert_eq!(told, ["3. August", "Dorf 3", ""]);
    // But not of a day that is not in the book.
    let of_seventh = Uuid::from_u128(1);
    year.review
        .photos
        .insert(of_seventh, super::testing::known(8, 7, 1, 1));
    let told = below(&mut year, 1, &[of_seventh]);
    assert_eq!(told, ["7. August", "", ""]);
}

#[test]
fn a_photo_of_another_chapter_brings_its_date_and_place_but_no_values() {
    let mut year = finished(ReviewKind::Mixed);
    let (at_home, skied) = (of_day(9, 9, 2), of_day(2, 20, 1));
    assert_eq!(
        below(&mut year, 1, &[at_home]),
        ["9. September", "Dorf 9", ""]
    );
    // What lies between is not told of.
    let told = below(&mut year, 1, &[of_day(8, 4, 2), at_home]);
    assert_eq!(told, ["4. August – 9. September", "Dorf 4", "40 km"]);
    let told = below(&mut year, 1, &[skied, of_day(8, 4, 2), of_day(8, 5, 2)]);
    assert_eq!(told, ["20. Februar – 5. August", "", "90 km"]);
    // Nor is it told of in another chapter that is of the same day.
    let same_day = year.told.chapters[1].days[1].date;
    year.told.chapters[2].days[1].date = same_day;
    assert_eq!(below(&mut year, 1, &[at_home]), ["4. August", "Dorf 9", ""]);
}

#[test]
fn a_photo_the_user_found_has_the_day_it_was_taken() {
    let mut year = finished(ReviewKind::Mixed);
    let mut found = |id: u128, day: Date| year.find(id, Some(at(day, 700)));
    let ridden = found(1, date(8, 5));
    let other = found(2, date(8, 20));
    let long_ago = found(
        3,
        Date::from_calendar_date(2019, time::Month::May, 12).unwrap(),
    );
    let before = found(
        4,
        Date::from_calendar_date(2019, time::Month::May, 9).unwrap(),
    );
    let unknown = year.find(5, None);
    // On a day of the chapter it is as good as its other photos; nobody knows where.
    assert_eq!(below(&mut year, 1, &[ridden]), ["5. August", "", "50 km"]);
    assert_eq!(below(&mut year, 1, &[other]), ["20. August", "", ""]);
    let told = below(&mut year, 1, &[of_day(8, 4, 2), other, other]);
    assert_eq!(told, ["4. – 20. August", "", "40 km"]);
    // A day of another year has to say so.
    assert_eq!(below(&mut year, 1, &[long_ago]), ["12. Mai 2019", "", ""]);
    let told = below(&mut year, 1, &[long_ago, before]);
    assert_eq!(told, ["9. – 12. Mai 2019", "", ""]);
    let told = below(&mut year, 1, &[long_ago, of_day(8, 4, 2)]);
    assert_eq!(told, ["12. Mai 2019 – 4. August 2030", "Dorf 4", "40 km"]);
    assert_eq!(below(&mut year, 1, &[unknown]), ["", "", ""]);
    let told = below(&mut year, 1, &[unknown, of_day(8, 4, 2)]);
    assert_eq!(told, ["4. August", "Dorf 4", "40 km"]);
}

/// The peak is that of the day, but nobody knows whether the found one shows it.
#[test]
fn what_a_day_reached_is_not_told_of_a_photo_from_elsewhere() {
    let mut year = finished(ReviewKind::Outdoor);
    let found = [1, 2].map(|id| year.find(id, Some(at(date(8, 3), 700))));
    let on_peak = of_day(8, 3, 1);
    assert_eq!(below(&mut year, 0, &[on_peak, found[0]])[1], PEAK);
    let told = below(&mut year, 0, &[on_peak, found[0], found[1]]);
    assert_eq!(told, ["3. August", "", "30 km"]);
}

#[test]
fn what_is_told_to_a_writer_is_kept() {
    let year = finished(ReviewKind::Mixed);
    let [skied, ridden, month] = &year.told.chapters[..] else {
        panic!("not three");
    };
    assert_eq!(ridden.plain, "Vier Tage mit dem Rad im August, 180 km.");
    for chapter in [skied, ridden] {
        assert!(chapter.facts.starts_with("Zeit: "));
        assert!(chapter.facts.contains("Eis mit Oma"));
    }
    assert!(
        ridden.facts.contains("3. bis 6. August"),
        "{}",
        ridden.facts
    );
    assert!(month.facts.is_empty() && month.plain.is_empty());
    // Only days with a tick, and of a chapter the review does not have nothing.
    assert_eq!(ridden.days.len(), 4);
    let mut other = year.review.clone();
    other.chapters[2].number = 9;
    let told = told_of(&other, &year.outline, &year.input, &year.named);
    assert!(told.chapters[2] == ChapterTold::default());
    assert!(told.chapters[..2] == year.told.chapters[..2]);
}

#[test]
fn what_is_told_is_stored_and_shows_nothing_private() {
    let mut year = finished(ReviewKind::Mixed);
    year.named.near_home = vec!["Geheimheim".into()];
    let told = told_of(&year.review, &year.outline, &year.input, &year.named);
    assert!(told == year.told);
    let stored = serde_json::to_string(&told).unwrap();
    assert!(stored.contains(r#""version":1"#) && !stored.contains("Geheimheim"));
    assert!(serde_json::from_str::<ReviewTold>(&stored).unwrap() == told);

    let chapter = &told.chapters[0];
    let day = &chapter.days[0];
    let shown = format!(
        "{told:?} {chapter:?} {day:?} {:?} {:?} {:?}",
        day.photos[0], chapter.recorded[0], chapter.recorded[0].amounts
    );
    for private in ["Kogel", "Dorf", "2030", "30000", "900", "Eis", "Skitour"] {
        assert!(!shown.contains(private), "{private}: {shown}");
    }
}
