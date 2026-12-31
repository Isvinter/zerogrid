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
