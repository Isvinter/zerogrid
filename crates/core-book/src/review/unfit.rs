//! Which photos are none for a review that is made already: nobody is offered for it what
//! the run that made it kept out.

use std::collections::{BTreeSet, HashSet};

use uuid::Uuid;

use super::words::{are_unsuitable, each_once, may_be_same, same_words};
use crate::calendar::same_time;
use crate::describe::{Description, Shows};
use crate::when::LocalTime;
use crate::work::Done;

/// A photo that is in the review or of its days. Without `Debug`: what it shows is private.
pub struct Labelled<'a> {
    pub id: Uuid,
    /// `None`: nobody knows.
    pub taken: Option<LocalTime>,
    /// What a model saw on it, which may be newer than the review.
    pub label: Option<&'a Description>,
}

/// Those that are unsuitable by their words or by what a model said for the review, those it
/// gave no answer for, and those that show the same as one of these; also what shows nothing
/// of use. `done` is what is done of the review.
pub fn none_for_review(done: &Done, photos: &[Labelled]) -> HashSet<Uuid> {
    let is_unfit = |photo: &Labelled| {
        let label = photo.label;
        let by_words = label.is_some_and(|label| are_unsuitable(Some(label.shows), &label.words));
        by_words || done.is_out(photo.id)
    };
    let words = |photo: &Labelled| -> BTreeSet<String> {
        photo
            .label
            .map_or_else(BTreeSet::new, |label| each_once(&label.words))
    };
    let unfit = photos.iter().filter(|photo| is_unfit(photo));
    let unfit: Vec<_> = unfit.map(|photo| (photo, words(photo))).collect();
    let is_same = |photo: &Labelled, (unfit, of_unfit): &(&Labelled, BTreeSet<String>)| {
        let Some((a, b)) = photo.taken.zip(unfit.taken) else {
            return photo.id == unfit.id;
        };
        let measured = done.measured.get(&photo.id);
        let measured = measured.zip(done.measured.get(&unfit.id));
        photo.id == unfit.id
            || same_time(a, b) && measured.is_some_and(|(a, b)| a.alike(b))
            || may_be_same(a, b) && same_words(&words(photo), of_unfit)
    };
    let is_none = |photo: &&Labelled| {
        let shows = photo.label.map(|label| label.shows);
        shows == Some(Shows::Other) || unfit.iter().any(|unfit| is_same(photo, unfit))
    };
    let none = photos.iter().filter(is_none);
    none.map(|photo| photo.id).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Kind;
    use crate::review::testing::{at, date};
    use crate::select::Judgement;

    fn label(shows: Shows, words: &str) -> Description {
        Description {
            shows,
            people: 0,
            words: words.split(' ').map(str::to_owned).collect(),
            sentence: String::new(),
        }
    }

    /// Which of these, each with its minute and its words, are none for a review.
    fn none(done: &Done, photos: &[(i64, Shows, &str)]) -> Vec<usize> {
        let labels: Vec<Description> = photos
            .iter()
            .map(|(_, shows, words)| label(*shows, words))
            .collect();
        let photos = photos.iter().zip(&labels).enumerate();
        let photos = photos.map(|(id, ((minute, ..), label))| Labelled {
            id: Uuid::from_u128(id as u128),
            taken: Some(at(date(5, 3), *minute)),
            label: Some(label),
        });
        let photos: Vec<Labelled> = photos.collect();
        let out = none_for_review(done, &photos);
        let out = photos.iter().filter(|photo| out.contains(&photo.id));
        out.map(|photo| photo.id.as_u128() as usize).collect()
    }

    const VIEW: Shows = Shows::Landscape;

    #[test]
    fn words_keep_a_photo_out_and_what_shows_the_same() {
        let photos = [
            (600, VIEW, "Bett Mann Lampe Nacktheit"),
            (601, VIEW, "Mann Bett Lampe"),
            // The same words on another day tell nothing, and others at the same time.
            (900, VIEW, "Mann Bett Lampe"),
            (601, VIEW, "Berg See Himmel"),
            (700, VIEW, "Rechnung Tisch"),
            (720, Shows::Other, "Himmel"),
        ];
        assert_eq!(none(&Done::default(), &photos), [0, 1, 4, 5]);
    }

    #[test]
    fn what_a_model_refused_stays_out() {
        let photos = [600, 700, 800].map(|minute| (minute, VIEW, "Himmel"));
        let mut done = Done::default();
        let unfit = Judgement::new(9.0, Kind::Unsuitable);
        done.marks.insert(Uuid::from_u128(0), Some(unfit));
        done.marks.insert(Uuid::from_u128(1), None);
        let fine = Judgement::new(6.0, Kind::Landscape);
        done.marks.insert(Uuid::from_u128(2), Some(fine));
        assert_eq!(none(&done, &photos), [0, 1]);
        // Nobody knows more of this one.
        let unknown = Labelled {
            id: Uuid::from_u128(1),
            taken: None,
            label: None,
        };
        assert_eq!(none_for_review(&done, &[unknown]).len(), 1);
    }
}
