//! Made-up years by the dice.

use super::*;

/// The same numbers every time.
struct Dice(u64);

impl Dice {
    fn roll(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as f64 / (1_u64 << 31) as f64
    }

    fn below(&mut self, end: usize) -> usize {
        (self.roll() * end as f64) as usize
    }
}

/// Some days around a few places all over the world, with recordings or without.
fn year(dice: &mut Dice) -> (ReviewInput, Outline, Named) {
    let mut input = ReviewInput::default();
    let mut outline = outlined(&input, ReviewKind::Mixed);
    let middles = 1 + dice.below(5);
    let middles: Vec<[f64; 2]> = (0..middles)
        .map(|_| [dice.roll() * 150.0 - 70.0, dice.roll() * 360.0 - 180.0])
        .collect();
    let mut named = Named::default();
    for number in 0..1 + dice.below(24) {
        let day = date(1 + number as u8 / 2, 1 + 14 * (number as u8 % 2));
        let middle = middles[dice.below(middles.len())];
        // From all on one spot to a whole country.
        let wide = [2.0, 60.0, 300.0][dice.below(3)];
        let mut place = |wide: f64| {
            let [lat, lon] = beside(
                middle,
                wide * (dice.roll() - 0.5),
                wide * (dice.roll() - 0.5),
            );
            [lat, (lon + 180.0).rem_euclid(360.0) - 180.0]
        };
        let (from, to, name) = (place(wide), place(wide), place(wide));
        let id = 1 + number as u128;
        let mut of_day = crate::review::OutlineDay {
            date: day,
            what: crate::review::DayKind::Ski,
            tours: Vec::new(),
            flights: Vec::new(),
            photos: Vec::new(),
            ticked: true,
        };
        if dice.below(4) == 0 {
            let photos = views(1000 * id, day, 3, "Ski", from);
            of_day.photos = photos.iter().map(|photo| photo.offer.id).collect();
            input.photos.extend(photos);
        } else {
            let activity = Activity::ALL[dice.below(7)];
            of_day.what = crate::review::DayKind::Tour(activity);
            of_day.tours.push(uuid::Uuid::from_u128(id));
            input.tours.push(tour(id, activity, day, [from, to]));
        }
        let chars = 3 + dice.below(40);
        let place = Place {
            name: format!("{}{number}", "Mit Name ".repeat(6)[..chars].trim()),
            kind: PlaceKind::Peak,
            at: name,
            ele: None,
        };
        named.days.push((day, vec![place]));
        outline.chapters.push(Chapter {
            id: uuid::Uuid::from_u128(id),
            kind: ChapterKind::Group,
            title: "Eine Überschrift ".repeat(1 + dice.below(5)),
            keywords: String::new(),
            ticked: true,
            own_title: false,
            days: vec![of_day],
        });
    }
    (input, outline, named)
}

#[test]
fn nothing_ever_lies_on_something_else() {
    let mut dice = Dice(2030);
    let (mut windows, mut names, mut elsewhere) = (0, 0, 0);
    for number in 0..1000 {
        let (input, outline, named) = year(&mut dice);
        let dir = Path::new("/nowhere");
        let kind = ReviewKind::Mixed;
        let page = map_page(kind, &input, &outline, &named, &NoGround, dir).unwrap();
        // Without heights there is a map only if there is a line.
        let marks = marks(kind, &input, &outline);
        assert_eq!(page.is_some(), marks.iter().any(Mark::is_way), "{number}");
        let Some(page) = page else { continue };
        check(&page);
        windows += page.insets.len();
        names += page.main.labels.len();
        elsewhere += usize::from(page.elsewhere > 0);
    }
    // The dice gave something of everything.
    assert!(
        windows > 1000 && names > 2000 && elsewhere > 200,
        "{windows} {names} {elsewhere}"
    );
}

#[test]
fn a_large_year_is_drawn_soon() {
    let mut input = at_home();
    let mut dice = Dice(7);
    for number in 0..500_u128 {
        let day = date(1 + (number / 42) as u8, 1 + (number % 28) as u8);
        let mut tour = hike(1 + number, day, HOME, 1.0);
        let sample = tour.line[0];
        let turn = dice.roll() * 6.0;
        let wide = 5.0 + 60.0 * dice.roll();
        tour.line = (0..2000)
            .map(|n| {
                let along = f64::from(n) / 2000.0;
                let away = wide * (along * std::f64::consts::PI).sin();
                let at = beside(
                    HOME,
                    away * (turn + along).sin(),
                    away * (turn + along).cos(),
                );
                crate::review::LinePoint { at, ..sample }
            })
            .collect();
        input.tours.push(tour);
    }
    let outline = outlined(&input, ReviewKind::Outdoor);
    let ground = Drawn::new(512, |[x, y]: [f64; 2]| {
        Some(((x + y) / 50.0) as f32 % 2_000.0)
    });
    let dir = tempfile::tempdir().unwrap();
    let began = std::time::Instant::now();
    let kind = ReviewKind::Outdoor;
    let page = map_page(
        kind,
        &input,
        &outline,
        &Named::default(),
        &ground,
        dir.path(),
    );
    assert_eq!(page.unwrap().unwrap().main.lines.len(), 500);
    // 5 s with optimisation, of which this knows nothing.
    let took = began.elapsed();
    assert!(took.as_secs() < 60, "{took:?}");
}
