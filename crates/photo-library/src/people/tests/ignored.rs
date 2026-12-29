//! Those who do not matter.

use super::*;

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
    let with = |to_emma: f32, to_ignored: f32| {
        let mut scene = Scene::new();
        scene.known(EMMA, [0]);
        scene.known(IGNORED, [1]);
        let face = scene.face(&[(0, to_emma), (1, to_ignored)]);
        scene.who(face)
    };
    assert_eq!(with(0.47, 0.40), Some((EMMA, Sure)));
    assert_eq!(with(0.47, 0.46), Some((EMMA, Unsure)));
    assert_eq!(with(0.47, 0.50), Some((EMMA, Unsure)));
    assert_eq!(with(0.47, 0.53), Some((IGNORED, Sure)));
    // Also who is too little alike to be found not to matter can be too close.
    assert_eq!(with(0.31, 0.44), Some((EMMA, Unsure)));
    assert_eq!(with(0.40, 0.449), Some((EMMA, Unsure)));
    assert_eq!(with(0.47, 0.44), Some((EMMA, Unsure)));
    assert_eq!(with(0.31, 0.301), Some((EMMA, Unsure)));
    assert_eq!(with(0.31, 0.29), Some((EMMA, Sure)));
}
