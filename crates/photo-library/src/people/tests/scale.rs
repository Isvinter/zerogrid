//! Many faces of many persons.

use super::*;

/// `known` persons with most of the faces, `strangers` with the others. The first
/// `named` persons have ten confirmed faces each.
/// Also who is on each face.
fn crowd(faces: usize, known: usize, strangers: usize, named: usize) -> (Scene, Vec<usize>) {
    let mut dice = Dice(42);
    let centres: Vec<Vec<f32>> = (0..known + strangers).map(|_| dice.direction()).collect();
    let (mut scene, mut truth) = (Scene::new(), Vec::new());
    scene.persons = (0..named)
        .map(|person| Person {
            id: Uuid::from_u128(5_000 + person as u128),
            name: Some("Emma".to_owned()),
        })
        .collect();
    for at in 0..faces {
        // Every stranger once, then one face in five.
        let who = match at < strangers || dice.below(5) == 0 {
            true => known + at % strangers.max(1),
            false => dice.below(known),
        };
        let likeness = 0.72 + 0.08 * dice.roll();
        // Two on each photo, but nobody twice.
        let photo = match truth.last() == Some(&who) {
            true => faces + at,
            false => at / 2,
        };
        let mut face = row(at, photo, dice.near(&centres[who], likeness));
        face.taken_ms = Some(at as i64 * DAY_MS / 10);
        scene.faces.push(face);
        truth.push(who);
        if who < named && scene.verdicts.len() < 10 * named && dice.below(4) == 0 {
            let person = scene.persons[who].id;
            scene.say(Uuid::from_u128(at as u128 + 1), Is(person));
        }
    }
    (scene, truth)
}

#[test]
fn in_a_crowd_nobody_is_mistaken() {
    let (scene, truth) = crowd(600, 6, 40, 3);
    let people = scene.sort_out();
    let is = |face: &Uuid| truth[face.as_u128() as usize - 1];
    for (face, named) in &people.named {
        assert_eq!(scene.persons[is(face)].id, named.person);
    }
    // All faces of the three are found, and all three others are a group each.
    let known = truth.iter().filter(|who| **who < 3).count();
    assert!(people.named.len() * 100 > known * 95);
    for group in &people.groups {
        assert!(
            group
                .faces
                .iter()
                .all(|face| is(face) == is(&group.faces[0]))
        );
    }
    let large = &people.groups[..3];
    let whole = |group: &Group| {
        let who = is(&group.faces[0]);
        who < 6 && group.faces.len() == truth.iter().filter(|other| **other == who).count()
    };
    assert!(large.iter().all(whole));
}

#[test]
fn the_order_of_what_is_given_makes_no_difference() {
    let (mut scene, _) = crowd(600, 6, 40, 3);
    scene.faces[11].photo = scene.faces[12].photo;
    let before = scene.sort_out();
    assert!(before.named.len() > 200 && before.groups.len() >= 3);
    let mut dice = Dice(7);
    for threads in [1, 3] {
        for at in (1..scene.faces.len()).rev() {
            scene.faces.swap(at, dice.below(at + 1));
        }
        scene.persons.reverse();
        scene.verdicts.values_mut().for_each(|said| said.reverse());
        let pool = rayon::ThreadPoolBuilder::new().num_threads(threads);
        let again = pool.build().unwrap().install(|| scene.sort_out());
        assert!(again == before);
    }
}

/// Times and memory: `cargo test --release -p photo-library people::tests::scale --
/// --ignored --nocapture`
#[test]
#[ignore = "takes a while, only of use with --release"]
fn sixty_thousand_faces_on_eight_threads() {
    let measure = |what: &str, scene: &Scene| {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(8);
        let start = std::time::Instant::now();
        let people = pool.build().unwrap().install(|| scene.sort_out());
        let calculated = start.elapsed();
        let photos = scene.photos();
        let start = std::time::Instant::now();
        let over = people.with(&photos, &scene.persons, &scene.verdicts);
        let laid_over = start.elapsed();
        assert!(over == people);
        let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
        let memory = status
            .lines()
            .filter(|line| line.contains("RSS") || line.contains("HWM"));
        println!(
            "{what}: {calculated:?}, laid over in {laid_over:?}, {} named, {} groups; {:?}",
            people.named.len(),
            people.groups.len(),
            memory.collect::<Vec<_>>()
        );
    };
    let (mut scene, _) = crowd(60_000, 30, 5_000, 30);
    measure("30 persons named", &scene);
    // The first 5,000 faces are of 5,000 strangers.
    scene.persons.push(everybody().remove(3));
    for face in 0..5_000 {
        scene.say(Uuid::from_u128(face + 1), Is(IGNORED));
    }
    measure("5,000 do not matter", &scene);
    scene.verdicts.clear();
    measure("nobody named", &scene);
    measure("only strangers", &crowd(60_000, 1, 60_000, 0).0);
}
