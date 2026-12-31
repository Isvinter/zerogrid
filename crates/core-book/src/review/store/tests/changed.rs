//! A list that is changed until there is a book.

use super::*;
use crate::BookError;
use crate::review::{OutlineEdit, OutlineEditError, apply_outline};

#[test]
fn a_changed_list_is_there_after_a_restart() {
    let place = Place::new();
    let id = place.draft(None);
    assert_eq!(place.reviews.outline(id).unwrap(), listed());
    let count = |list: &mut StoredOutline| {
        retitle(list)?;
        list.made_from = Uuid::from_u128(78);
        Ok(list.outline.chapters.len())
    };
    let chapters = place.reviews.change_outline(id, count).unwrap();
    let mut expected = listed();
    assert_eq!(chapters, expected.outline.chapters.len());
    retitle(&mut expected).unwrap();
    expected.made_from = Uuid::from_u128(78);
    let again = Reviews::at(place.dir.path());
    assert_eq!(again.outline(id).unwrap(), expected);
    assert_eq!(again.state(id).unwrap().stage, ReviewStage::Draft);
}

#[test]
fn a_list_can_be_changed_until_there_is_a_book() {
    let place = Place::new();
    let reviews = &place.reviews;
    let id = place.run(None);
    let kept = done();
    reviews.keep(id, &kept).unwrap();
    for why in [Why::Stopped, Why::ModelGone, Why::Failed] {
        let stage = ReviewStage::Book(Progress::Unfinished(why));
        reviews.set_stage(id, stage, vec!["Weg".into()]).unwrap();
        reviews.change_outline(id, retitle).unwrap();
        // Nothing else is another.
        let state = reviews.state(id).unwrap();
        assert_eq!((state.stage, state.remarks.len()), (stage, 1));
        assert_eq!(reviews.done(id).unwrap(), kept);
    }
    reviews.finish(id, &made(), Vec::new()).unwrap();
    let before = reviews.outline(id).unwrap();
    assert!(finished_already(reviews.change_outline(id, |_| Ok(()))));
    // The program ended before the state was stored.
    reviews.set_stage(id, STOPPED, Vec::new()).unwrap();
    let never = |_: &mut StoredOutline| -> Result<(), StoreError> { panic!("it was asked") };
    assert!(finished_already(reviews.change_outline(id, never)));
    assert_eq!(reviews.outline(id).unwrap(), before);
}

#[test]
fn a_change_that_fails_or_is_refused_changes_nothing() {
    let place = Place::new();
    let reviews = &place.reviews;
    let id = place.draft(None);
    let file = place.of(id, OUTLINE);
    // Not one byte: so it shows whether it was written at all.
    let spaced = [&b" "[..], &fs::read(&file).unwrap()].concat();
    fs::write(&file, &spaced).unwrap();
    let failed = reviews.change_outline(id, |list| {
        retitle(list)?;
        Err::<(), _>(BookError::Typeset("no".into()).into())
    });
    assert!(matches!(failed, Err(StoreError::Book(_))));
    let nobody = OutlineEdit::Join {
        chapter: Uuid::from_u128(1),
    };
    let input = full();
    let refused = reviews.change_outline(id, |list| {
        Ok(apply_outline(&mut list.outline, &input, nobody))
    });
    assert_eq!(refused.unwrap(), Err(OutlineEditError::NotHere));
    assert_eq!(fs::read(&file).unwrap(), spaced);
}

#[test]
fn changes_wait_for_each_other() {
    let place = Place::new();
    let id = place.draft(None);
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                // Of its own, as a command of the page may have it.
                let reviews = Reviews::at(place.dir.path());
                for _ in 0..10 {
                    let longer = |list: &mut StoredOutline| {
                        list.outline.chapters[0].keywords.push('x');
                        Ok(())
                    };
                    reviews.change_outline(id, longer).unwrap();
                }
            });
        }
    });
    let list = place.reviews.outline(id).unwrap();
    let keywords = &list.outline.chapters[0].keywords;
    assert_eq!(keywords.matches('x').count(), 40);
}
