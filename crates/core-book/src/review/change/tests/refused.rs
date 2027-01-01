//! What cannot be done, and how an edit is sent.

use super::*;

#[test]
fn what_is_not_there_is_refused_and_changes_nothing() {
    let mut book = book();
    let photo = of_day(8, 5, 5);
    let next_colour = |page| ReviewEdit::NextColour { page };
    let text = |chapter| ReviewEdit::ChapterText {
        chapter,
        text: None,
    };
    let title = |chapter| ReviewEdit::ChapterTitle {
        chapter,
        title: None,
    };
    let place = |chapter, page| ReviewEdit::Place {
        chapter,
        page,
        place: None,
    };
    let cut = |chapter, page| ReviewEdit::NextCut { chapter, page };
    let remove = |chapter, page| ReviewEdit::RemovePage { chapter, page };
    let cases = [
        (put(Photos(1, 9), 0, photo), NotHere),
        (put(Photos(9, 0), 0, photo), NotHere),
        (put(Opener(2), 0, photo), NotHere),
        (put(Opener(9), 0, photo), NotHere),
        (put(Map, 0, photo), NotHere),
        (put(Closing, 0, photo), NotHere),
        (put(Photos(1, 1), 0, Uuid::from_u128(5)), NotHere),
        (put(Photos(1, 1), 1, photo), Changed),
        (put(Cover, 1, photo), Changed),
        (out(1, 9, 0), NotHere),
        (out(9, 0, 0), NotHere),
        (out(1, 1, 1), Changed),
        (count(1, 1, 0), NotHere),
        (count(1, 1, 5), NotHere),
        (count(1, 9, 1), NotHere),
        (cut(1, 1), NoOther),
        (cut(1, 9), NotHere),
        (remove(1, 9), NotHere),
        (remove(9, 0), NotHere),
        (insert(9, None), NotHere),
        (insert(1, Some(4)), NotHere),
        (next_colour(Map), NotHere),
        (next_colour(Numbers), NotHere),
        (next_colour(Closing), NotHere),
        (next_colour(Opener(2)), NotHere),
        (next_colour(Photos(1, 9)), NotHere),
        (back(Map), NotHere),
        (back(Closing), NotHere),
        (back(Opener(2)), NotHere),
        (back(Photos(1, 9)), NotHere),
        (text(9), NotHere),
        (text(2), NotHere),
        (title(9), NotHere),
        (place(1, 9), NotHere),
    ];
    for (at, (edit, error)) in cases.into_iter().enumerate() {
        let edit = book.as_seen(edit);
        assert_eq!(book.apply(edit.clone()), Err(error), "{at}: {edit:?}");
        assert!(book.review == book.proposed, "{at}: {edit:?}");
    }
    // Another photo than the user saw.
    for edit in [
        put(Photos(1, 1), 0, photo),
        out(1, 1, 0),
        put(Cover, 0, photo),
    ] {
        assert_eq!(book.apply(edit), Err(Changed));
        assert!(book.review == book.proposed);
    }
}

/// It must not lose its photo for that.
#[test]
fn a_page_the_proposal_does_not_have_cannot_go_back() {
    let mut book = book();
    let whole = book.proposed.clone();
    book.proposed.chapters.truncate(1);
    book.proposed.numbers.figures.clear();
    book.proposed.numbers.rows.clear();
    let before = book.review.clone();
    for page in [Opener(1), Photos(1, 0), Photos(2, 0), Numbers] {
        assert_eq!(book.apply(back(page)), Err(NoProposal), "{page:?}");
        assert_eq!(book.as_proposed(page), None, "{page:?}");
        assert!(book.review == before);
    }
    // Hidden there it is known all the same.
    book.proposed = whole;
    book.proposed.hidden.insert(Numbers);
    assert_eq!(book.as_proposed(Numbers), Some(true));
}

#[test]
fn an_edit_is_sent_as_json_and_tells_no_text() {
    let edits = [
        (
            ReviewEdit::Title("Geheim".into()),
            r#"{"title":"Geheim"}"#,
            "Title",
        ),
        (
            ReviewEdit::ChapterText {
                chapter: 1,
                text: Some("Geheim".into()),
            },
            r#"{"chapter_text":{"chapter":1,"text":"Geheim"}}"#,
            "ChapterText",
        ),
        (
            insert(1, None),
            r#"{"insert_page":{"chapter":1,"after":null}}"#,
            "InsertPage",
        ),
        (
            back(Photos(1, 2)),
            r#"{"as_proposed":{"page":{"photos":[1,2]}}}"#,
            "AsProposed",
        ),
        (
            ReviewEdit::Hide {
                page: Map,
                hidden: true,
            },
            r#"{"hide":{"page":"map","hidden":true}}"#,
            "Hide",
        ),
    ];
    for (edit, json, shown) in edits {
        assert_eq!(serde_json::to_string(&edit).unwrap(), json);
        assert!(serde_json::from_str::<ReviewEdit>(json).unwrap() == edit);
        assert_eq!(format!("{edit:?}"), shown);
    }
    let photo = of_day(8, 5, 5);
    let brought = put(Opener(1), 0, photo).brings();
    assert_eq!(brought, Some((photo, Opener(1), 0)));
    assert_eq!(out(1, 1, 0).brings(), None);
}
