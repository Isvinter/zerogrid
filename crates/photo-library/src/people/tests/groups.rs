use super::*;

/// The numbers of faces in each group.
fn sizes(scene: &Scene) -> Vec<usize> {
    let groups = scene.sort_out().groups;
    groups.iter().map(|group| group.faces.len()).collect()
}

#[test]
fn a_group_has_at_least_three_faces() {
    let mut scene = Scene::new();
    let mut faces = vec![scene.face(&[(0, 0.8)]), scene.face(&[(0, 0.8)])];
    assert!(sizes(&scene).is_empty());
    faces.push(scene.face(&[(0, 0.8)]));
    let groups = scene.sort_out().groups;
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].faces, faces);
    assert_eq!(groups[0].examples.len(), 3);
}

#[test]
fn faces_of_a_group_are_alike_from_the_limit_on() {
    let with = |likeness: f32| {
        let mut scene = Scene::new();
        for _ in 0..4 {
            scene.face(&[(0, likeness.sqrt())]);
        }
        sizes(&scene)
    };
    assert_eq!(with(0.401), [4]);
    assert!(with(0.399).is_empty());
}

#[test]
fn small_faces_are_left_out() {
    let mut scene = Scene::new();
    let faces = [0; 3].map(|_| scene.face(&[(0, 0.8)]));
    scene.row(faces[1]).width_px = 40;
    assert_eq!(sizes(&scene), [3]);
    scene.row(faces[1]).width_px = 39;
    assert!(sizes(&scene).is_empty());
}

#[test]
fn who_is_somebody_or_a_question_is_in_no_group() {
    let mut scene = Scene::new();
    scene.known(EMMA, [1]);
    scene.known(IGNORED, [2]);
    for part in [0.35, 0.25, 0.1, 0.1, 0.1] {
        scene.face(&[(0, 0.8), (1, part)]);
    }
    scene.face(&[(0, 0.8), (2, 0.5)]);
    assert_eq!(sizes(&scene), [3]);
}

#[test]
fn a_chain_is_no_group() {
    // Each is alike to the one before and the one after by 0.5, to no other.
    let mut scene = Scene::new();
    let half = 0.5_f32.sqrt();
    for at in 0..12 {
        scene.face(&[(at, half), (at + 1, half)]);
    }
    assert!(sizes(&scene).is_empty());
}

#[test]
fn groups_that_grew_alike_become_one() {
    let mut scene = Scene::new();
    // Alike only to those that come later.
    scene.face(&[(0, 1.0)]);
    scene.face(&[(1, 1.0)]);
    for _ in 0..3 {
        scene.face(&[(0, 0.63), (1, 0.62)]);
    }
    assert_eq!(sizes(&scene), [5]);
}

#[test]
fn faces_of_one_photo_are_different_persons() {
    let mut scene = Scene::new();
    let first = scene.face_on(1, &[(0, 0.8)]);
    let beside = scene.face_on(1, &[(0, 0.8)]);
    scene.face(&[(0, 0.8)]);
    scene.face(&[(0, 0.8)]);
    let groups = scene.sort_out().groups;
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].faces.len(), 3);
    assert!(groups[0].faces.contains(&first) && !groups[0].faces.contains(&beside));
}

#[test]
fn the_same_face_twice_on_a_photo_is_one_person() {
    let mut scene = Scene::new();
    for _ in 0..3 {
        scene.face_on(1, &[(0, 0.99)]);
    }
    let groups = scene.sort_out().groups;
    assert_eq!(groups[0].faces.len(), 3);
    assert_eq!(groups[0].examples.len(), 1);
}

#[test]
fn groups_with_faces_of_one_photo_stay_apart() {
    let mut scene = Scene::new();
    // As in `groups_that_grew_alike_become_one`.
    let one = scene.face_on(1, &[(0, 1.0)]);
    let other = scene.face_on(1, &[(1, 1.0)]);
    for _ in 0..3 {
        scene.face(&[(0, 0.63), (1, 0.62)]);
    }
    let groups = scene.sort_out().groups;
    assert_eq!(groups[0].faces.len(), 4);
    assert!(groups[0].faces.contains(&one) && !groups[0].faces.contains(&other));
}

#[test]
fn the_largest_group_comes_first() {
    let mut scene = Scene::new();
    for (direction, faces) in [(0, 3), (1, 5), (2, 4), (3, 3)] {
        for _ in 0..faces {
            scene.face(&[(direction, 0.8)]);
        }
    }
    assert_eq!(sizes(&scene), [5, 4, 3, 3]);
    let groups = scene.sort_out().groups;
    assert!(groups[2].faces[0] < groups[3].faces[0]);
}

#[test]
fn the_examples_are_as_different_as_possible() {
    let mut scene = Scene::new();
    // Many that are nearly the same, and few that are not.
    for _ in 0..30 {
        scene.face(&[(0, 0.8), (1, 0.55)]);
    }
    let different = [2, 3, 4].map(|own| scene.face(&[(0, 0.8), (own, 0.55)]));
    let largest = scene.faces[7].id;
    scene.row(largest).width_px = 300;
    let groups = scene.sort_out().groups;
    let examples = &groups[0].examples;
    assert_eq!(groups[0].faces.len(), 33);
    assert_eq!(examples.len(), 12);
    assert_eq!(examples[0], largest);
    assert!(different.iter().all(|face| examples[1..4].contains(face)));
}

#[test]
fn of_copies_one_is_an_example() {
    let mut scene = Scene::new();
    scene.face(&[(0, 0.8), (1, 0.6)]);
    scene.face(&[(0, 0.8), (1, 0.6)]);
    scene.face(&[(0, 0.8), (2, 0.6)]);
    scene.face(&[(0, 0.8), (3, 0.6)]);
    let groups = scene.sort_out().groups;
    assert_eq!(groups[0].faces.len(), 4);
    assert_eq!(groups[0].examples.len(), 3);
}
