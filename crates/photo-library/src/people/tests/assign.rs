use super::*;

/// What a face is that is this much alike to the only known one of Emma.
fn alike(likeness: f32) -> Option<(Uuid, Standing)> {
    let mut scene = Scene::new();
    scene.known(EMMA, [0]);
    let face = scene.face(&[(0, likeness)]);
    scene.who(face)
}

#[test]
fn the_limits_are_as_agreed() {
    assert_eq!(alike(0.301), Some((EMMA, Sure)));
    assert_eq!(alike(0.299), Some((EMMA, Unsure)));
    assert_eq!(alike(0.221), Some((EMMA, Unsure)));
    assert_eq!(alike(0.219), None);
}

#[test]
fn what_the_user_said_is_confirmed() {
    let mut scene = Scene::new();
    let known = scene.known(EMMA, [0, 1]);
    let named = scene.sort_out().named;
    assert_eq!(named.len(), 2);
    assert_eq!(named[&known[0]].standing, Confirmed);
    assert_eq!(named[&known[0]].likeness, 1.0);
}

#[test]
fn the_mean_of_the_three_most_alike_counts() {
    let mut scene = Scene::new();
    scene.known(EMMA, 0..5);
    let above = scene.face(&[(0, 0.40), (1, 0.30), (2, 0.21), (3, 0.10)]);
    let below = scene.face(&[(4, 0.40), (3, 0.30), (2, 0.19), (0, 0.10)]);
    assert_eq!(scene.who(above), Some((EMMA, Sure)));
    assert_eq!(scene.who(below), Some((EMMA, Unsure)));
}

#[test]
fn with_two_known_faces_the_mean_of_both_counts() {
    let mut scene = Scene::new();
    scene.known(EMMA, [0, 1]);
    let above = scene.face(&[(0, 0.40), (1, 0.21)]);
    let below = scene.face(&[(0, 0.40), (1, 0.19)]);
    assert_eq!(scene.who(above), Some((EMMA, Sure)));
    assert_eq!(scene.who(below), Some((EMMA, Unsure)));
}

#[test]
fn the_same_picture_counts_once() {
    // The likeness of the other two confirmed ones to the first.
    let with = |likeness: f32| {
        let mut scene = Scene::new();
        scene.known(EMMA, [0, 1, 2]);
        for _ in 0..2 {
            let other = scene.face(&[(0, likeness)]);
            scene.say(other, Is(EMMA));
        }
        let face = scene.face(&[(0, 0.44), (1, 0.15), (2, 0.15)]);
        scene.who(face)
    };
    assert_eq!(with(0.975), Some((EMMA, Unsure)));
    assert_eq!(with(0.965), Some((EMMA, Sure)));
}

#[test]
fn a_copy_of_a_face_that_is_not_confirmed_does_not_speak_for_it() {
    let mut scene = Scene::new();
    scene.known(EMMA, [0, 1, 2]);
    let parts = [(0, 0.46), (1, 0.15), (2, 0.15), (3, 0.862)];
    let (face, copy) = (scene.face(&parts), scene.face(&parts));
    assert_eq!(scene.who(face), Some((EMMA, Unsure)));
    assert_eq!(scene.who(copy), Some((EMMA, Unsure)));
    scene.say(copy, Is(EMMA));
    assert_eq!(scene.who(face), Some((EMMA, Sure)));
}

/// Emma is known by one face; another is this much alike to it, and a third is not
/// alike to the first, but to the second.
fn over_a_hit(likeness: f32) -> (Scene, Uuid) {
    let mut scene = Scene::new();
    scene.known(EMMA, [0]);
    scene.face(&[(0, likeness), (1, 0.85)]);
    let third = scene.face(&[(1, 0.8), (2, 0.6)]);
    (scene, third)
}

#[test]
fn a_very_sure_hit_speaks_for_the_person() {
    let (scene, third) = over_a_hit(0.451);
    assert_eq!(scene.who(third), Some((EMMA, Sure)));
    let (scene, third) = over_a_hit(0.449);
    assert_eq!(scene.who(third), None);
}

#[test]
fn a_hit_of_a_hit_speaks_for_nobody() {
    let (mut scene, third) = over_a_hit(0.451);
    let fourth = scene.face(&[(2, 0.99)]);
    assert_eq!(scene.who(third), Some((EMMA, Sure)));
    assert_eq!(scene.who(fourth), None);
}

#[test]
fn a_hit_near_to_two_persons_speaks_for_none() {
    let with = |to_oma: f32| {
        let mut scene = Scene::new();
        scene.known(EMMA, [0]);
        scene.known(OMA, [3]);
        scene.face(&[(0, 0.50), (3, to_oma), (1, 0.7)]);
        let third = scene.face(&[(1, 0.99)]);
        scene.who(third)
    };
    assert_eq!(with(0.44), Some((EMMA, Sure)));
    assert_eq!(with(0.46), None);
}

#[test]
fn a_hit_the_user_denied_speaks_for_nobody() {
    let (mut scene, third) = over_a_hit(0.5);
    let hit = scene.faces[1].id;
    scene.say(hit, IsNot(EMMA));
    assert_eq!(scene.who(hit), None);
    assert_eq!(scene.who(third), None);
}

#[test]
fn a_hit_beside_a_confirmed_face_speaks_for_nobody() {
    let mut scene = Scene::new();
    let known = scene.face_on(1, &[(0, 1.0)]);
    scene.say(known, Is(EMMA));
    let sister = scene.face_on(1, &[(0, 0.5), (1, 0.8)]);
    let third = scene.face(&[(1, 0.9)]);
    assert_eq!(scene.who(sister), None);
    assert_eq!(scene.who(third), None);
}

#[test]
fn of_two_hits_on_a_photo_the_better_one_speaks() {
    let mut scene = Scene::new();
    scene.known(EMMA, [0]);
    let less = scene.face_on(1, &[(0, 0.5), (1, 0.85)]);
    let third = scene.face(&[(1, 0.95)]);
    assert_eq!(scene.who(third), Some((EMMA, Sure)));
    let more = scene.face_on(1, &[(0, 0.6)]);
    assert_eq!(scene.who(more), Some((EMMA, Sure)));
    assert_eq!(scene.who(less), None);
    assert_eq!(scene.who(third), None);
}

#[test]
fn a_no_leaves_the_next_person() {
    let mut scene = Scene::new();
    scene.known(EMMA, [0]);
    scene.known(OMA, [1]);
    let face = scene.face(&[(0, 0.42), (1, 0.40)]);
    assert_eq!(scene.who(face), Some((EMMA, Unsure)));
    scene.say(face, IsNot(EMMA));
    // Nobody is close to Oma any more.
    assert_eq!(scene.who(face), Some((OMA, Sure)));
    scene.say(face, IsNot(OMA));
    assert_eq!(scene.who(face), None);
}

#[test]
fn two_persons_nearly_as_alike_are_not_sure() {
    let with = |to_oma: f32| {
        let mut scene = Scene::new();
        scene.known(EMMA, [0]);
        scene.known(OMA, [1]);
        let face = scene.face(&[(0, 0.40), (1, to_oma)]);
        scene.who(face)
    };
    assert_eq!(with(0.349), Some((EMMA, Sure)));
    assert_eq!(with(0.351), Some((EMMA, Unsure)));
    assert_eq!(with(0.401), Some((OMA, Unsure)));
}

#[test]
fn a_person_below_the_question_can_still_be_too_close() {
    let mut scene = Scene::new();
    scene.known(EMMA, [0]);
    scene.known(OMA, [1]);
    let face = scene.face(&[(0, 0.31), (1, 0.27)]);
    let limits = Limits {
        unsure: 0.29,
        ..Limits::default()
    };
    let people = sort_out(&scene.faces, &scene.persons, &scene.verdicts, limits);
    assert_eq!(who(&people, face), Some((EMMA, Unsure)));
}

#[test]
fn a_person_is_on_a_photo_once() {
    let mut scene = Scene::new();
    scene.known(EMMA, [0]);
    let less = scene.face_on(1, &[(0, 0.41)]);
    let more = scene.face_on(1, &[(0, 0.43)]);
    let elsewhere = scene.face_on(2, &[(0, 0.41)]);
    assert_eq!(scene.who(more), Some((EMMA, Sure)));
    assert_eq!(scene.who(less), None);
    assert_eq!(scene.who(elsewhere), Some((EMMA, Sure)));
}

#[test]
fn two_persons_on_a_photo_are_told_apart() {
    let mut scene = Scene::new();
    scene.known(EMMA, [0]);
    scene.known(OMA, [1]);
    let emma = scene.face_on(1, &[(0, 0.44), (1, 0.2)]);
    let oma = scene.face_on(1, &[(1, 0.44), (0, 0.2)]);
    assert_eq!(scene.who(emma), Some((EMMA, Sure)));
    assert_eq!(scene.who(oma), Some((OMA, Sure)));
}

#[test]
fn a_confirmed_face_wins_against_a_more_alike_one() {
    let mut scene = Scene::new();
    scene.known(EMMA, [0]);
    scene.known(OMA, [1]);
    let confirmed = scene.face_on(1, &[(5, 1.0)]);
    scene.say(confirmed, Is(EMMA));
    let other = scene.face_on(1, &[(0, 0.9), (1, 0.35)]);
    let people = scene.sort_out();
    assert_eq!(who(&people, confirmed), Some((EMMA, Confirmed)));
    // It cannot be Emma, so nobody is close to Oma.
    assert_eq!(who(&people, other), Some((OMA, Sure)));
}

#[test]
fn who_loses_a_person_to_a_guess_is_not_sure_to_be_the_next() {
    let mut scene = Scene::new();
    scene.known(EMMA, [0]);
    scene.known(OMA, [1]);
    let more = scene.face_on(1, &[(0, 0.44)]);
    let less = scene.face_on(1, &[(0, 0.42), (1, 0.33)]);
    assert_eq!(scene.who(more), Some((EMMA, Sure)));
    assert_eq!(scene.who(less), Some((OMA, Unsure)));
}

#[test]
fn a_child_is_compared_with_faces_of_its_age() {
    let years = |years: i64| Some(years * 365 * DAY_MS);
    let mut scene = Scene::new();
    let small = scene.known(EMMA, [0, 1, 2]);
    let large = scene.known(EMMA, [3, 4, 5]);
    let face = scene.face(&[(3, 0.4), (4, 0.4), (5, 0.4), (0, 0.1), (1, 0.1)]);
    small
        .iter()
        .for_each(|f| scene.row(*f).taken_ms = years(40));
    large
        .iter()
        .for_each(|f| scene.row(*f).taken_ms = years(50));

    // Without a time all of them count.
    assert_eq!(scene.who(face), Some((EMMA, Sure)));
    scene.row(face).taken_ms = years(50);
    assert_eq!(scene.who(face), Some((EMMA, Sure)));
    scene.row(face).taken_ms = years(40);
    assert_eq!(scene.who(face), None);
    // Only two of that age are too few.
    scene.row(small[2]).taken_ms = None;
    assert_eq!(scene.who(face), Some((EMMA, Sure)));
}

#[test]
fn the_same_age_is_up_to_18_months() {
    let with = |days: i64| {
        let mut scene = Scene::new();
        let near = scene.known(EMMA, [0, 1, 2]);
        scene.known(EMMA, [3, 4, 5]);
        let face = scene.face(&[(3, 0.4), (4, 0.4), (5, 0.4)]);
        for known in near {
            scene.row(known).taken_ms = Some(days * DAY_MS);
        }
        scene.row(face).taken_ms = Some(0);
        scene.who(face)
    };
    assert_eq!(with(547), None);
    assert_eq!(with(-547), None);
    assert_eq!(with(549), Some((EMMA, Sure)));
    assert_eq!(with(-549), Some((EMMA, Sure)));
}

#[test]
fn copies_are_not_three_faces_of_an_age() {
    let mut scene = Scene::new();
    let copies = scene.known(EMMA, [0, 0, 0]);
    scene.known(EMMA, [3, 4, 5]);
    let face = scene.face(&[(3, 0.4), (4, 0.4), (5, 0.4)]);
    scene.row(face).taken_ms = Some(0);
    for copy in copies {
        scene.row(copy).taken_ms = Some(0);
    }
    assert_eq!(scene.who(face), Some((EMMA, Sure)));
}

#[test]
fn what_followed_from_a_mistake_goes_with_it() {
    let (mut scene, third) = over_a_hit(0.5);
    let before = sort_out(
        &scene.faces,
        &scene.persons,
        &HashMap::new(),
        Limits::default(),
    );
    assert!(before.named.is_empty());
    assert_eq!(scene.sort_out().named.len(), 3);
    assert_eq!(scene.who(third), Some((EMMA, Sure)));
    scene.verdicts.clear();
    assert_eq!(scene.sort_out(), before);
}

#[test]
fn an_unknown_person_or_face_does_no_harm() {
    let mut scene = Scene::new();
    let known = scene.known(EMMA, [0]);
    let face = scene.face(&[(0, 0.4)]);
    scene.say(Uuid::from_u128(77), Is(EMMA));
    scene.say(face, IsNot(Uuid::from_u128(78)));
    assert_eq!(scene.who(face), Some((EMMA, Sure)));
    scene.persons.retain(|person| person.id != EMMA);
    assert!(scene.sort_out().named.is_empty());
    assert_eq!(scene.who(known[0]), None);
}

#[test]
fn nothing_gives_nothing() {
    assert_eq!(Scene::new().sort_out(), People::default());
}

#[test]
fn who_does_not_matter_is_found_by_a_single_face() {
    let with = |likeness: f32| {
        let mut scene = Scene::new();
        // Strangers who have nothing in common.
        scene.known(IGNORED, [0, 1, 2, 3]);
        let face = scene.face(&[(2, likeness)]);
        scene.who(face)
    };
    assert_eq!(with(0.451), Some((IGNORED, Sure)));
    // Never a question.
    assert_eq!(with(0.449), None);
}

#[test]
fn who_is_like_one_who_does_not_matter_speaks_for_nobody() {
    let mut scene = Scene::new();
    scene.known(IGNORED, [0]);
    scene.face(&[(0, 0.6), (1, 0.8)]);
    let third = scene.face(&[(1, 0.9)]);
    assert_eq!(scene.who(third), None);
}

#[test]
fn many_on_a_photo_do_not_matter() {
    let mut scene = Scene::new();
    scene.known(IGNORED, [0, 1]);
    let confirmed = scene.face_on(1, &[(5, 1.0)]);
    scene.say(confirmed, Is(IGNORED));
    let (one, two) = (scene.face_on(1, &[(0, 0.6)]), scene.face_on(1, &[(1, 0.5)]));
    assert_eq!(scene.who(one), Some((IGNORED, Sure)));
    assert_eq!(scene.who(two), Some((IGNORED, Sure)));
}

#[test]
fn who_may_be_somebody_is_asked_about() {
    let with = |to_ignored: f32| {
        let mut scene = Scene::new();
        scene.known(EMMA, [0]);
        scene.known(IGNORED, [1]);
        let face = scene.face(&[(0, 0.47), (1, to_ignored)]);
        scene.who(face)
    };
    assert_eq!(with(0.40), Some((EMMA, Sure)));
    assert_eq!(with(0.46), Some((EMMA, Unsure)));
    assert_eq!(with(0.50), Some((EMMA, Unsure)));
    assert_eq!(with(0.53), Some((IGNORED, Sure)));
}
