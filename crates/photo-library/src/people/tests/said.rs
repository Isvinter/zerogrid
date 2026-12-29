use super::*;

impl Scene {
    pub fn photos(&self) -> HashMap<Uuid, [u8; 32]> {
        self.faces
            .iter()
            .map(|face| (face.id, face.photo))
            .collect()
    }

    /// What was calculated before, with what the user said since then.
    fn laid_over(&self, before: &People) -> People {
        before.with(&self.photos(), &self.persons, &self.verdicts)
    }
}

#[test]
fn nothing_new_changes_nothing() {
    let mut scene = Scene::new();
    scene.known(EMMA, [0]);
    scene.known(IGNORED, [1, 2]);
    for part in [0.4, 0.25, 0.0, 0.0, 0.0] {
        scene.face(&[(5, 0.8), (0, part)]);
    }
    let before = scene.sort_out();
    assert_eq!((before.named.len(), before.groups.len()), (5, 1));
    assert_eq!(scene.laid_over(&before), before);
}

#[test]
fn a_yes_and_a_no_count_at_once() {
    let mut scene = Scene::new();
    scene.known(EMMA, [0]);
    let faces = [0; 4].map(|_| scene.face(&[(0, 0.25)]));
    let before = scene.sort_out();
    assert_eq!(who(&before, faces[0]), Some((EMMA, Unsure)));
    scene.say(faces[0], Is(EMMA));
    scene.say(faces[1], IsNot(EMMA));
    scene.say(faces[2], IsNot(OMA));
    scene.say(faces[3], Is(OMA));
    let after = scene.laid_over(&before);
    assert_eq!(who(&after, faces[0]), Some((EMMA, Confirmed)));
    assert_eq!(after.named[&faces[0]].likeness, 1.0);
    assert_eq!(who(&after, faces[1]), None);
    assert_eq!(who(&after, faces[2]), Some((EMMA, Unsure)));
    assert_eq!(who(&after, faces[3]), Some((OMA, Confirmed)));
}

#[test]
fn a_yes_takes_the_person_from_others_on_the_photo() {
    let mut scene = Scene::new();
    scene.known(EMMA, [0]);
    scene.known(IGNORED, [1]);
    let guessed = scene.face_on(1, &[(0, 0.4)]);
    let stranger = scene.face_on(1, &[(1, 0.6)]);
    let (emma, other) = (scene.face_on(1, &[]), scene.face_on(1, &[]));
    let before = scene.sort_out();
    scene.say(emma, Is(EMMA));
    scene.say(other, Is(IGNORED));
    let after = scene.laid_over(&before);
    assert_eq!(who(&after, guessed), None);
    assert_eq!(who(&after, stranger), Some((IGNORED, Sure)));
}

#[test]
fn what_is_taken_back_is_not_confirmed() {
    let mut scene = Scene::new();
    let known = scene.known(EMMA, [0, 1]);
    let before = scene.sort_out();
    scene.verdicts.remove(&known[0]);
    let after = scene.laid_over(&before);
    assert_eq!(who(&after, known[0]), None);
    assert_eq!(who(&after, known[1]), Some((EMMA, Confirmed)));
}

#[test]
fn guesses_go_with_the_last_confirmed_face() {
    let mut scene = Scene::new();
    let emma = scene.known(EMMA, [0, 0]);
    let ignored = scene.known(IGNORED, [1]);
    let sure = scene.face(&[(0, 0.4)]);
    let question = scene.face(&[(0, 0.25)]);
    let stranger = scene.face(&[(1, 0.6)]);
    let before = scene.sort_out();
    assert_eq!(before.named.len(), 6);
    scene.verdicts.remove(&emma[0]);
    let after = scene.laid_over(&before);
    assert_eq!(who(&after, sure), Some((EMMA, Sure)));
    assert_eq!(who(&after, question), Some((EMMA, Unsure)));
    scene.verdicts.remove(&emma[1]);
    let after = scene.laid_over(&before);
    assert_eq!(who(&after, sure), None);
    assert_eq!(who(&after, question), None);
    assert_eq!(who(&after, stranger), Some((IGNORED, Sure)));
    scene.verdicts.remove(&ignored[0]);
    assert!(scene.laid_over(&before).named.is_empty());
}

#[test]
fn who_is_gone_has_no_faces() {
    let mut scene = Scene::new();
    scene.known(EMMA, [0]);
    scene.known(OMA, [1]);
    let face = scene.face(&[(0, 0.4)]);
    let deleted = scene.face(&[(1, 0.4)]);
    let before = scene.sort_out();
    assert_eq!(before.named.len(), 4);
    scene.persons.retain(|person| person.id != EMMA);
    scene.faces.retain(|row| row.id != deleted);
    let after = scene.laid_over(&before);
    assert_eq!(who(&after, face), None);
    assert_eq!(after.named.len(), 1);
}

/// Groups of 20 and of 4 faces.
fn two_groups() -> (Scene, People) {
    let mut scene = Scene::new();
    for (direction, faces) in [(0, 20), (1, 4)] {
        for _ in 0..faces {
            scene.face(&[(direction, 0.8)]);
        }
    }
    let before = scene.sort_out();
    assert_eq!(before.groups.len(), 2);
    (scene, before)
}

#[test]
fn a_named_face_leaves_its_group() {
    let (mut scene, before) = two_groups();
    let examples = &before.groups[0].examples;
    scene.say(examples[3], Is(EMMA));
    let after = scene.laid_over(&before);
    assert_eq!(after.groups.len(), 2);
    assert_eq!(after.groups[0].faces.len(), 19);
    assert_eq!(after.groups[0].examples.len(), 11);
    assert!(!after.groups[0].faces.contains(&examples[3]));
    // A no says nothing of a group.
    scene.say(examples[4], IsNot(EMMA));
    assert_eq!(scene.laid_over(&before), after);
}

#[test]
fn a_named_group_is_not_asked_about_again() {
    let (mut scene, before) = two_groups();
    // All the user saw but two they took out.
    for face in &before.groups[0].examples[2..] {
        scene.say(*face, Is(EMMA));
    }
    let after = scene.laid_over(&before);
    assert_eq!(after.groups, before.groups[1..]);
    // The calculation agrees.
    assert_eq!(scene.sort_out().groups, after.groups);
}

#[test]
fn too_few_that_are_left_are_no_group() {
    let (mut scene, before) = two_groups();
    let small = &before.groups[1].faces;
    scene.say(small[0], Is(EMMA));
    assert_eq!(scene.laid_over(&before).groups[1].faces.len(), 3);
    let gone = small[1];
    scene.faces.retain(|row| row.id != gone);
    assert_eq!(scene.laid_over(&before).groups.len(), 1);
}

#[test]
fn the_largest_group_stays_the_first() {
    let mut scene = Scene::new();
    for (direction, faces) in [(0, 15), (1, 14)] {
        for _ in 0..faces {
            scene.face(&[(direction, 0.8)]);
        }
    }
    let before = scene.sort_out();
    for face in &before.groups[0].examples[..2] {
        scene.say(*face, Is(EMMA));
    }
    let after = scene.laid_over(&before);
    assert_eq!(after.groups[0], before.groups[1]);
    assert_eq!(after.groups[1].faces.len(), 13);
}
