//! How often the map is asked, and how long a whole year takes.

use std::time::{Duration, Instant};

use super::*;

#[test]
fn the_map_is_asked_once_for_what_is_near_together() {
    let mut input = one_hike(TOP, 2100.0);
    let views = views(1_000, date(5, 3), 80, "Himmel", TOP);
    input
        .photos
        .extend(from(views, PhotoFrom::Tour(Uuid::from_u128(1))));
    let outline = outlined(&input, ReviewKind::Outdoor);
    let ground = drawn(vec![peak("Beispielspitze", TOP, 2104)]);
    let named = name_places(&input, &outline, &ground);
    assert_eq!(named.strip.len(), 92);
    assert!(ground.asked.get() <= 4, "{}", ground.asked.get());
}

/// A hundred tours with full lines and 1,500 photos, thousands of places on the map.
#[test]
fn a_whole_year_is_named_quickly() {
    let mut input = at_home();
    let mut map = Vec::new();
    for id in 1..=100u128 {
        let day = date(1 + (id % 10) as u8, 1 + (id % 28) as u8);
        let top = beside(
            km(60.0 + (id / 10) as f64 * 10.0),
            (id % 10) as f64 * 10_000.0,
        );
        let mut tour = hike(id, day, top, 2100.0);
        let (from, to) = (tour.line[0], tour.line[2]);
        let steps = (0..2000).map(|step| {
            let part = 1.0 - f64::from((step - 1000i32).abs()) / 1000.0;
            LinePoint {
                at: [0, 1].map(|axis| from.at[axis] + (to.at[axis] - from.at[axis]) * part),
                ele: Some(800.0 + 1300.0 * part as f32),
                time: Some(at(day, 540 + i64::from(step) / 10)),
            }
        });
        tour.line = steps.collect();
        add_tour(&mut input, tour, 15);
        for i in 0..40 {
            let at = beside(top, f64::from(i) * 230.0 - 4_000.0);
            let kind = [Peak, Pass, Hut, Town][i as usize % 4];
            map.push(place(kind, &format!("Name {id} {i}"), at, Some(1500 + i)));
        }
        map.push(peak("Spitze", top, 2104));
    }
    let outline = outlined(&input, ReviewKind::Outdoor);
    let begun = Instant::now();
    let named = name_places(&input, &outline, &drawn(map));
    assert!(named.strip.len() > 1_000);
    let limit = if cfg!(debug_assertions) { 20 } else { 2 };
    assert!(begun.elapsed() < Duration::from_secs(limit));
}
