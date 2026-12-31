//! What is no photo for a book, by its words or by what the model says.

use super::*;

/// Finds each photo with one of these numbers unsuitable, and gives it the best mark.
struct Strict(Vec<Vec<u8>>);

impl Judge for Strict {
    fn judge(&self, jpeg: &[u8]) -> Result<Judgement, ModelError> {
        Ok(match self.0.iter().any(|unfit| unfit == jpeg) {
            true => Judgement::new(9.0, Kind::Unsuitable),
            false => Judgement::new(6.0, Kind::Landscape),
        })
    }
}

fn told(count: &str) -> String {
    format!("{count} draußen (Bildschirmfotos, Buchseiten, Intimes).")
}

fn made(files: &Files, judge: Option<&dyn Judge>, done: &mut ReviewDone) -> (Review, Vec<String>) {
    let kind = ReviewKind::Mixed;
    let outline = outlined(&files.input, kind);
    let helpers = ReviewHelpers { judge, ..NOBODY };
    let made = files.make(
        "made",
        &order(kind),
        &outline,
        &helpers,
        done,
        &to_the_end(),
    );
    made.unwrap()
}

#[test]
fn what_is_unsuitable_is_left_out_and_counted_without_a_name() {
    needs_ffmpeg!();
    let mut files = Files::year(4);
    let by_bike = |input: &ReviewInput| -> Vec<usize> {
        let photos = input.photos.iter().enumerate();
        let photos = photos.filter(|(_, p)| (300..700).contains(&p.offer.id.as_u128()));
        photos.map(|(at, _)| at).collect()
    };
    let photos = by_bike(&files.input);
    let (_, remarks) = made(&files, None, &mut ReviewDone::default());
    assert!(!remarks.iter().any(|r| r.contains("ungeeignet")));

    let id = |files: &Files, at: usize| files.input.photos[at].offer.id;
    let private = id(&files, photos[0]);
    files.input.photos[photos[0]].words = vec!["Mann".into(), "Nacktheit".into()];
    let (review, remarks) = made(&files, None, &mut ReviewDone::default());
    assert!(!review.photos.contains_key(&private));
    let one = told("1 Foto ist ungeeignet und bleibt");
    assert!(remarks.contains(&one), "{remarks:?}");

    // One of a minute later has nearly the same words, but not the one that tells.
    let words = |words: &str| words.split(' ').map(str::to_owned).collect::<Vec<_>>();
    let near = (photos[0], photos[1]);
    let before = files.input.photos[near.1].clone();
    let began = files.input.photos[near.0].offer.taken.0;
    files.input.photos[near.0].words = words("Bett Mann Lampe Nacktheit");
    files.input.photos[near.1].words = words("Mann Bett Lampe");
    files.input.photos[near.1].offer.taken.0 = began + 60_000;
    let (review, remarks) = made(&files, None, &mut ReviewDone::default());
    assert!(!review.photos.contains_key(&before.offer.id));
    let alike = "1 Foto zeigt fast dasselbe wie eines davon und bleibt auch draußen.";
    assert!(remarks.contains(&one) && remarks.contains(&alike.to_owned()));
    files.input.photos[near.1] = before;

    files.input.photos[photos[1]].words = vec!["Berg".into(), "Screenshot".into()];
    let mut done = ReviewDone::default();
    made(&files, Some(&Strict(Vec::new())), &mut done);
    let copy = |id: Uuid| files.folder("made").join(PHOTOS).join(format!("{id}.jpg"));
    let unfit = [id(&files, photos[4]), id(&files, photos[9])];
    let seen = unfit.map(|id| crate::picture::for_model(&copy(id)).unwrap());
    let judge = Strict(seen.into());
    let mut done = ReviewDone::default();
    let (review, remarks) = made(&files, Some(&judge), &mut done);
    for id in unfit {
        assert!(!review.photos.contains_key(&id));
    }
    let four = told("4 Fotos sind ungeeignet und bleiben");
    assert!(remarks.contains(&four), "{remarks:?}");
    tells_nothing_private(&remarks);
    // What was found out holds.
    assert_eq!(made(&files, Some(&judge), &mut done), (review, remarks));
}

/// Says nothing about the photos with these copies.
struct Refusing(Vec<Vec<u8>>);

impl Judge for Refusing {
    fn judge(&self, jpeg: &[u8]) -> Result<Judgement, ModelError> {
        match self.0.iter().any(|refused| refused == jpeg) {
            true => Err(ModelError::Answer("secret words".into())),
            false => Ok(Judgement::new(6.0, Kind::Landscape)),
        }
    }
}

#[test]
fn what_the_model_refuses_to_judge_is_in_no_review() {
    needs_ffmpeg!();
    let files = Files::year(4);
    let (whole, _) = made(&files, None, &mut ReviewDone::default());
    // Those with the best places.
    let large = whole.chapters.iter().filter_map(|c| c.opener);
    let refused: Vec<Uuid> = large.chain(whole.cover.photo).collect();
    assert!(refused.len() >= 3);
    let copy = |id: &Uuid| files.folder("made").join(PHOTOS).join(format!("{id}.jpg"));
    let seen = refused
        .iter()
        .map(|id| crate::picture::for_model(&copy(id)).unwrap());
    let judge = Refusing(seen.collect());
    let mut done = ReviewDone::default();
    let (review, remarks) = made(&files, Some(&judge), &mut done);
    assert!(refused.iter().all(|id| !review.photos.contains_key(id)));
    assert!(review.cover.photo.is_some());
    let told = format!(
        "{} Fotos konnte das Modell nicht beurteilen, sie bleiben draußen.",
        refused.len()
    );
    assert!(remarks.contains(&told), "{remarks:?}");
    tells_nothing_private(&remarks);
    assert_eq!(made(&files, Some(&judge), &mut done), (review, remarks));
    // Nor if nobody is asked any more. The photos have labels, but that is told all the same.
    let (review, remarks) = made(&files, None, &mut done);
    assert!(refused.iter().all(|id| !review.photos.contains_key(id)));
    assert!(remarks.contains(&told), "{remarks:?}");
}

#[test]
fn without_a_model_it_is_told_how_many_photos_nobody_checked() {
    needs_ffmpeg!();
    let mut files = Files::year(4);
    let nobody = |remarks: &[String]| {
        let mut remarks = remarks.iter();
        remarks.any(|r| r.contains("hat niemand geprüft"))
    };
    let (_, remarks) = made(&files, None, &mut ReviewDone::default());
    assert!(!nobody(&remarks), "{remarks:?}");
    for photo in &mut files.input.photos {
        photo.words.clear();
        photo.offer.shows = None;
    }
    let (review, remarks) = made(&files, None, &mut ReviewDone::default());
    assert!(!review.photos.is_empty() && nobody(&remarks), "{remarks:?}");
    // Unless it is known that a model found them fit.
    let mut done = ReviewDone::default();
    done.photos.checked = review.photos.keys().copied().collect();
    assert!(!nobody(&made(&files, None, &mut done).1));
    let judge = Refusing(Vec::new());
    let (_, remarks) = made(&files, Some(&judge), &mut ReviewDone::default());
    assert!(!nobody(&remarks), "{remarks:?}");
}
