//! Where the photos are now, without looking at each.

use super::*;

fn named(files: usize) -> Vec<(String, u8)> {
    (1..=files as u8).map(|n| (format!("{n}.jpg"), n)).collect()
}

fn put_named(f: &Fixture, folder: Uuid, files: usize) {
    let names = named(files);
    let names: Vec<(&str, u8)> = names.iter().map(|(name, c)| (&**name, *c)).collect();
    f.put(None, folder, &names);
}

#[test]
fn each_photo_has_a_file_of_a_connected_folder() {
    let f = Fixture::new();
    let (a, b) = (f.folder(None, "a"), f.folder(None, "b"));
    f.put(None, a, &[("1.jpg", 1), ("2.jpg", 2)]);
    f.put(None, b, &[("also.jpg", 1), ("sub/3.jpg", 3)]);
    let id = |content| f.photo(None, content).unwrap().id;
    let ids = [id(1), id(2), id(3)];
    let (root_a, root_b) = (f.root(None, a), f.root(None, b));

    let found = f.library.reachable(None).unwrap();
    assert!(found.away.is_empty());
    assert_eq!(found.files.len(), 3);
    assert_eq!(found.files[&ids[0]], root_a.join("1.jpg"));
    assert_eq!(found.files[&ids[2]], root_b.join("sub/3.jpg"));

    // As if its disk was taken off. What the other folder has too is still there.
    let aside = f.dir.path().join("aside");
    fs::rename(&root_a, &aside).unwrap();
    for empty_place in [false, true] {
        if empty_place {
            fs::create_dir(&root_a).unwrap();
        }
        let found = f.library.reachable(None).unwrap();
        assert_eq!(found.away, [a]);
        assert_eq!(found.files.len(), 2);
        assert_eq!(found.files[&ids[0]], root_b.join("also.jpg"));
        assert!(!found.files.contains_key(&ids[1]));
    }
    // It is seen at once that it is back, also before it is read again.
    fs::remove_dir(&root_a).unwrap();
    fs::rename(&aside, &root_a).unwrap();
    assert!(f.library.reachable(None).unwrap().away.is_empty());
}

#[test]
fn a_folder_that_lost_some_photos_is_connected() {
    let f = Fixture::new();
    let (a, empty) = (f.folder(None, "a"), f.folder(None, "empty"));
    put_named(&f, a, 100);
    let root = f.root(None, a);
    // The first and the last ones, as a user tidies.
    for n in (1..=30).chain(60..=100) {
        fs::remove_file(root.join(format!("{n}.jpg"))).unwrap();
    }
    let found = f.library.reachable(None).unwrap();
    assert!(found.away.is_empty(), "{empty}");
    assert_eq!(found.files.len(), 100);
}

#[test]
fn of_several_files_one_that_is_there_is_taken() {
    let f = Fixture::new();
    let (a, b) = (f.folder(None, "a"), f.folder(None, "b"));
    f.put(None, a, &[("1.jpg", 1), ("2.jpg", 2), ("twice.jpg", 2)]);
    f.put(None, b, &[("also.jpg", 1), ("other.jpg", 9)]);
    let ids = [1, 2].map(|content| f.photo(None, content).unwrap().id);
    let (root_a, root_b) = (f.root(None, a), f.root(None, b));
    // Deleted since both were read; the folders are connected still.
    for gone in ["1.jpg", "2.jpg"] {
        fs::remove_file(root_a.join(gone)).unwrap();
    }
    let found = f.library.reachable(None).unwrap();
    assert!(found.away.is_empty());
    assert_eq!(found.files[&ids[0]], root_b.join("also.jpg"));
    assert_eq!(found.files[&ids[1]], root_a.join("twice.jpg"));

    // And whichever folder is looked at first.
    f.put(None, a, &[("1.jpg", 1)]);
    fs::remove_file(root_b.join("also.jpg")).unwrap();
    let found = f.library.reachable(None).unwrap();
    assert_eq!(found.files[&ids[0]], root_a.join("1.jpg"));
}

#[test]
fn missing_files_and_those_of_others_are_nowhere() {
    let f = Fixture::new();
    let (a, b) = (f.folder(None, "a"), f.folder(OTHER, "b"));
    f.put(None, a, &[("1.jpg", 1), ("2.jpg", 2)]);
    f.put(OTHER, b, &[("3.jpg", 3)]);
    let gone = f.photo(None, 1).unwrap().id;
    f.gone(None, a, &["1.jpg"]);
    let found = f.library.reachable(None).unwrap();
    assert_eq!(found.files.len(), 1);
    assert!(!found.files.contains_key(&gone));
    let of_other = f.library.reachable(OTHER).unwrap();
    assert_eq!(of_other.files.len(), 1);
    fs::rename(f.root(OTHER, b), f.dir.path().join("aside")).unwrap();
    assert!(f.library.reachable(None).unwrap().away.is_empty());
    assert_eq!(f.library.reachable(OTHER).unwrap().away, [b]);
}

#[test]
fn folders_that_are_away_are_known_without_their_photos() {
    let f = Fixture::new();
    let (a, b) = (f.folder(None, "a"), f.folder(None, "b"));
    let other = f.folder(OTHER, "c");
    put_named(&f, a, 3);
    put_named(&f, b, 2);
    f.put(OTHER, other, &[("1.jpg", 1)]);
    let away = || f.library.away(None).unwrap();
    assert!(away().is_empty());
    let aside = f.dir.path().join("aside");
    let changes = f.library.changes();
    fs::rename(f.root(None, b), &aside).unwrap();
    assert_eq!(away(), [b]);
    assert!(f.library.away(OTHER).unwrap().is_empty());
    // Nothing else tells of it.
    assert_eq!(f.library.changes(), changes);
    fs::rename(&aside, f.root(None, b)).unwrap();
    assert!(away().is_empty());
}
