//! What was deleted is not left in the file.

use face_prints::{DIM, Print};

use super::people::face;
use super::*;
use crate::NewFace;
use crate::Verdict::Is;

const NAME: &str = "Emma Unverwechselbar";

/// A print whose bytes are found in a file.
fn marked() -> (Print, Vec<u8>) {
    // Eight equal numbers of length 1 together.
    let mark = 11_585_i16.to_le_bytes().repeat(8);
    let mut bytes = vec![0; 2 * DIM];
    bytes[..mark.len()].copy_from_slice(&mark);
    (Print::from_bytes(&bytes).unwrap(), mark)
}

fn emma(f: &Fixture, owner: Owner) -> Vec<u8> {
    let (print, mark) = marked();
    f.tour(owner, 1, 1);
    let found = f.search(owner, 1, &[NewFace { print, ..face(0.1) }]);
    f.say(owner, found[0], Is(f.named(owner, NAME)));
    mark
}

impl Fixture {
    fn log(&self) -> PathBuf {
        self.dir.path().join("data").join(format!("{FILE}-wal"))
    }

    /// Whether the file or its log has these bytes.
    fn holds(&self, bytes: &[u8]) -> bool {
        let file = self.dir.path().join("data").join(FILE);
        [file, self.log()].iter().any(|file| {
            let content = fs::read(file).unwrap_or_default();
            content.windows(bytes.len()).any(|part| part == bytes)
        })
    }
}

#[test]
fn nothing_of_forgotten_persons_is_left_in_the_file() {
    for owner in [None, USER] {
        let f = Fixture::new();
        let mark = emma(&f, owner);
        // Also in the file itself, not only in its log.
        let checkpoint = "PRAGMA wal_checkpoint(PASSIVE)";
        let done = f.library.conn().query_row(checkpoint, [], |_| Ok(()));
        done.unwrap();
        assert!(f.holds(NAME.as_bytes()) && f.holds(&mark));
        match owner {
            None => f.library.forget_persons(None).unwrap(),
            Some(user) => f.library.delete_of(user).unwrap(),
        }
        assert!(!f.holds(NAME.as_bytes()) && !f.holds(&mark));
        assert_eq!(fs::metadata(f.log()).unwrap().len(), 0);
    }
}

#[test]
fn a_file_opened_again_overwrites_what_goes_too() {
    let f = Fixture::new();
    let mark = emma(&f, None);
    let Fixture { dir, library } = f;
    drop(library);
    let library = Library::open(&dir.path().join("data")).unwrap();
    let f = Fixture { dir, library };
    assert!(f.holds(&mark));
    f.library.forget_persons(None).unwrap();
    assert!(!f.holds(&mark));
}

#[test]
fn persons_are_forgotten_also_while_somebody_reads_the_file() {
    let f = Fixture::new();
    emma(&f, None);
    let reader = Connection::open(f.dir.path().join("data").join(FILE)).unwrap();
    reader
        .execute_batch("BEGIN; SELECT * FROM persons")
        .unwrap();
    let mut stmt = reader.prepare("SELECT name FROM persons").unwrap();
    let mut rows = stmt.query([]).unwrap();
    rows.next().unwrap().unwrap();
    f.library.forget_persons(None).unwrap();
    assert!(f.names(None).is_empty());
    // And everything goes on.
    f.named(None, "Oma");
}
