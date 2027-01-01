use std::path::PathBuf;

use core_stats::{FlightInput, TourInput};
use core_track::Activity;
use uuid::Uuid;

use super::*;
use crate::describe::Shows;

fn point(at: usize, ele: Option<f32>) -> LinePoint {
    LinePoint {
        at: [47.0 + at as f64 * 1e-5, 11.0],
        ele,
        time: Some(LocalTime(at as i64 * 1000)),
    }
}

/// Of this many points, the one at `top` is the highest.
fn line(points: usize, top: usize) -> Vec<LinePoint> {
    let ele = |at| Some(if at == top { 900.0 } else { 500.0 });
    (0..points).map(|at| point(at, ele(at))).collect()
}

#[test]
fn a_line_of_2000_points_stays_as_it_is() {
    for points in [0, 1, 2, 1999, 2000] {
        let line = line(points, 7);
        assert_eq!(thinned(line.clone()), line, "{points}");
    }
}

#[test]
fn a_longer_line_keeps_its_ends_and_the_highest_point() {
    for points in [2001, 2002, 3999, 4000, 100_000] {
        for top in [0, 1, 1000, points - 2, points - 1] {
            let whole = line(points, top);
            let thin = thinned(whole.clone());
            assert!((1900..=2000).contains(&thin.len()), "{}", thin.len());
            assert_eq!((thin[0], thin.last()), (whole[0], whole.last()));
            assert!(thin.contains(&whole[top]), "{points} {top}");
            // In their order, each once, and nowhere a large gap.
            let steps = thin.windows(2);
            let steps = steps.map(|two| two[1].time.unwrap().0 - two[0].time.unwrap().0);
            let most = (points as i64 / 1900 + 1) * 1000;
            assert!(steps.clone().all(|step| (1..=most).contains(&step)));
        }
    }
}

#[test]
fn elevations_that_are_none_are_not_the_highest() {
    let mut whole = line(5000, 1234);
    whole[1235].ele = None;
    whole[1236].ele = Some(f32::NAN);
    assert!(thinned(whole.clone()).contains(&whole[1234]));
    let flat: Vec<_> = (0..5000).map(|at| point(at, None)).collect();
    let thin = thinned(flat.clone());
    assert_eq!((thin[0], thin.last()), (flat[0], flat.last()));
}

#[test]
fn nothing_private_is_in_the_debug_output() {
    let tour = Uuid::from_u128(1);
    let time = LocalTime(1_373_702_400_000);
    let mut input = ReviewInput {
        tours: vec![ReviewTour {
            id: tour,
            activity: Activity::Hike,
            start: time,
            end: time,
            line: line(3, 1),
            values: TourInput {
                id: tour,
                name: Some("Geheimtal".into()),
                sections: Vec::new(),
                energy_kcal: Vec::new(),
            },
            notes: vec!["Geheimnotiz".into()],
            standing: Standing::Counts,
        }],
        flights: vec![ReviewFlight {
            start: time,
            end: time,
            line: line(3, 1),
            values: FlightInput {
                id: Uuid::from_u128(2),
                label: "Geheimberg".into(),
                at_ms: Some(time.0),
                day: Some("2013-07-13".into()),
                duration_s: Some(1373),
                max_altitude_m: None,
                path_m: None,
                max_climb_mps: None,
                min_climb_mps: None,
                site: Some("Geheimberg".into()),
            },
        }],
        photos: vec![ReviewPhoto {
            offer: Offer {
                id: Uuid::from_u128(3),
                file: PathBuf::from("/geheim/bild.jpg"),
                taken: time,
                persons: vec![Uuid::from_u128(0xabcdef)],
                faces: Vec::new(),
                people: 1,
                shows: Some(Shows::People),
            },
            place: Some([47.5, 11.5]),
            words: vec!["Geheimwort".into()],
            sentence: "Geheimsatz.".into(),
            from: PhotoFrom::Tour(tour),
            always_outdoor: true,
        }],
        away: Away {
            photos: vec![AwayPhoto {
                id: Uuid::from_u128(0xabcdef),
                taken: time,
                from: PhotoFrom::None,
            }],
            recordings: vec![AwayRecording {
                id: Uuid::from_u128(0xabcdef),
                activity: Activity::Flight,
                start: time,
                end: time,
                line: Vec::new(),
                notes: vec!["geheim".into()],
                photos: vec![Uuid::from_u128(0xabcdef)],
            }],
        },
        around: vec![Been {
            day: time.date(),
            at: [47.5, 11.5],
            begin: true,
            within: false,
        }],
        out: Out::default(),
        unlabelled: 4,
        problems: vec!["Geheimproblem".into()],
    };
    input.out.photos = input.photos.clone();
    input.out.recorded.insert((None, time.date()));
    let told = [
        format!("{input:?}"),
        format!("{:?}", input.tours),
        format!("{:?}", input.flights),
        format!("{:?}", input.photos),
        format!("{:?} {:?}", input.away.photos, input.away.recordings),
        format!("{:?}", input.around),
        format!("{:?}", input.tours[0].line),
    ];
    for told in &told {
        for private in [
            "eheim", "1373", "2013", "47", "11.", "900", "500", "abcdef", ".jpg",
        ] {
            assert!(!told.contains(private), "{private}: {told}");
        }
    }
    assert!(told[0].contains("tours: 1") && told[0].contains("unlabelled: 4"));
    assert!(told[0].contains("out: 1"), "{}", told[0]);
    assert!(told[1].contains("Counts") && told[1].contains("line: 3"));
    assert!(told[3].contains("words: 1"), "{}", told[3]);
}
