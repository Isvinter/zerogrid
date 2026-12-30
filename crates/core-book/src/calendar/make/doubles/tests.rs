use tempfile::TempDir;

use super::*;
use crate::calendar::shortlist::tests::{at, offer};

const EMMA: Uuid = Uuid::from_u128(1 << 100);
const OMA: Uuid = Uuid::from_u128(2 << 100);

fn id(number: usize) -> Uuid {
    Uuid::from_u128(number as u128)
}

/// The original of the 1st of May.
fn photo(number: usize) -> Known {
    Known {
        offer: offer(number, at(2027, 5, 1, 600)),
        measured: Measured {
            width: 3600,
            height: 2700,
            sharpness: 100.0,
            exposure: 1.0,
            print: 0xf0f0,
            middle: 0.5,
        },
        mark: None,
    }
}

/// As a messenger sends it, so many days later.
fn sent(number: usize, days: i64) -> Known {
    let mut copy = photo(number);
    (copy.measured.width, copy.measured.height) = (1600, 1200);
    // Small photos are sharper.
    copy.measured.sharpness = 200.0;
    copy.offer.taken = at(2027, 5, 1, days * 24 * 60);
    copy
}

fn with(change: impl Fn(&mut Known), mut photo: Known) -> Known {
    change(&mut photo);
    photo
}

/// The numbers of the copies, each with that of its original. The copy of each
/// photo says what `content` gives for its number.
fn pairs_of(known: &[Known], content: impl Fn(usize) -> usize) -> Vec<(usize, usize)> {
    let dir = TempDir::new().unwrap();
    let number = |id: Uuid| id.as_u128() as usize;
    for photo in known {
        let id = photo.offer.id;
        let copy = dir.path().join(format!("{id}.jpg"));
        std::fs::write(copy, content(number(id)).to_string()).unwrap();
    }
    let numbers = |known: &[Known]| {
        let pairs = doubles(known, dir.path()).unwrap().into_iter();
        let mut pairs: Vec<_> = pairs.map(|(a, b)| (number(a), number(b))).collect();
        pairs.sort_unstable();
        pairs
    };
    let pairs = numbers(known);
    let mut turned = known.to_vec();
    turned.reverse();
    assert_eq!(numbers(&turned), pairs);
    pairs
}

/// Each with a content of its own.
fn pairs(known: &[Known]) -> Vec<(usize, usize)> {
    pairs_of(known, |number| number)
}

#[test]
fn a_smaller_copy_is_one_by_its_size_day_and_looks() {
    let print = |bits: u64| move |copy: &mut Known| copy.measured.print ^= bits;
    let size = |w, h| move |copy: &mut Known| (copy.measured.width, copy.measured.height) = (w, h);
    let hour = |copy: &mut Known| copy.offer.taken.0 += 3_600_000;
    let of_original = |copy: &mut Known| copy.offer.taken = photo(1).offer.taken;
    // With an id before that of the original, and after it.
    for n in [0, 3] {
        for (is_copy, copy) in [
            (true, sent(n, 0)),
            (true, sent(n, 1)),
            (true, sent(n, 30)),
            (false, sent(n, 31)),
            (false, sent(n, -1)),
            (true, with(print(0b11), sent(n, 30))),
            (false, with(print(0b111), sent(n, 1))),
            // On the same day or moment more may differ.
            (true, with(print(0x3ff), sent(n, 0))),
            (true, with(print(0x3ff), with(of_original, sent(n, 0)))),
            (false, with(print(0x7ff), sent(n, 0))),
            (false, with(hour, sent(n, 0))),
            (false, with(hour, sent(n, 1))),
            (true, with(size(3000, 2250), sent(n, 1))),
            (false, with(size(2000, 1125), sent(n, 1))),
            (false, with(size(1200, 1600), sent(n, 1))),
            (false, with(size(3600, 2700), sent(n, 1))),
        ] {
            let expected = if is_copy { vec![(n, 1)] } else { vec![] };
            let told = format!("{:?}", copy.measured);
            assert_eq!(pairs(&[photo(1), copy]), expected, "{told}");
        }
    }
    // Without the original it is a photo like others.
    assert!(pairs(&[sent(2, 0)]).is_empty());
}

#[test]
fn equal_numbers_do_not_make_the_same_content() {
    let known = [photo(1), photo(2)];
    assert!(pairs(&known).is_empty());
    assert_eq!(pairs_of(&known, |_| 7), [(2, 1)]);
}

#[test]
fn of_the_same_content_that_stands_of_which_most_is_known() {
    let day_only = |known: &mut Known| known.offer.taken = at(2027, 4, 1, 0);
    let earlier = |known: &mut Known| known.offer.taken.0 -= 60_000;
    let person = |known: &mut Known| known.offer.persons = vec![EMMA];
    let face = |known: &mut Known| known.offer.faces = vec![[0.1; 4]];
    for (stands, first, second) in [
        (1, photo(1), photo(2)),
        (2, photo(1), with(earlier, photo(2))),
        (2, with(earlier, photo(1)), with(face, photo(2))),
        (2, with(face, photo(1)), with(person, photo(2))),
        (2, with(day_only, photo(1)), photo(2)),
    ] {
        let known = [first, second];
        assert_eq!(pairs_of(&known, |_| 7), [(3 - stands, stands)]);
    }
}

#[test]
fn all_copies_lead_to_the_one_original() {
    // The same file twice, one of them a day later by its clock; what was sent
    // then is a copy of that one only, and so is a still smaller one of it.
    let next_day = |known: &mut Known| known.offer.taken = at(2027, 5, 2, 10);
    let smallest = |known: &mut Known| {
        (known.measured.width, known.measured.height) = (800, 600);
    };
    let known = [
        photo(1),
        with(next_day, photo(2)),
        sent(3, 31),
        with(smallest, sent(4, 40)),
    ];
    let content = |number| if number <= 2 { 7 } else { number };
    assert_eq!(pairs_of(&known, content), [(2, 1), (3, 1), (4, 1)]);
}

#[test]
fn of_two_much_the_same_the_copy_is_of_the_nearer_one() {
    let near = with(|known| known.measured.print ^= 0b11, photo(1));
    assert_eq!(pairs(&[near, photo(2), sent(3, 5)]), [(3, 2)]);
}

#[test]
fn the_original_learns_whom_the_copy_shows() {
    let mut original = offer(1, at(2027, 5, 1, 600));
    original.persons = vec![EMMA];
    original.faces = vec![[0.4, 0.4, 0.1, 0.1]];
    let mut copy = offer(2, at(2027, 5, 9, 0));
    copy.persons = vec![OMA, EMMA];
    // A little beside, as in another size, and one more.
    copy.faces = vec![[0.41, 0.39, 0.1, 0.1], [0.7, 0.4, 0.1, 0.1]];
    (copy.people, copy.shows) = (2, Some(crate::describe::Shows::People));
    let other = offer(3, at(2027, 5, 1, 600));
    let mut offers = vec![copy, other.clone(), original.clone()];
    leave_out(&[(id(2), id(1))], &mut offers);
    original.persons = vec![EMMA, OMA];
    original.faces.push([0.7, 0.4, 0.1, 0.1]);
    (original.people, original.shows) = (2, Some(crate::describe::Shows::People));
    assert!(offers == [other, original]);
}
