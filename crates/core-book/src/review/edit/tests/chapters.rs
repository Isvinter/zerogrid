//! Chapters that are joined and split.

use super::*;

fn keywords(outline: &mut Outline, chapter: usize, words: &str) {
    outline.chapters[chapter].keywords = words.to_owned();
}

#[test]
fn two_chapters_become_the_first_one() {
    let (input, mut outline) = year();
    let all = everything(&outline, &input);
    let (first, title) = (id(&outline, HIKE), outline.chapters[HIKE].title.clone());
    keywords(&mut outline, HIKE, "Regen");
    keywords(&mut outline, RIDE, "Eis am Hafen");
    outline.chapters[RIDE].title = "Ans Meer".into();
    outline.chapters[RIDE].own_title = true;
    change(&mut outline, &input, OutlineEdit::Join { chapter: first });
    assert_eq!(outline.chapters.len(), 4);
    let joined = &outline.chapters[HIKE];
    assert_eq!((joined.id, &joined.title), (first, &title));
    assert_eq!(joined.keywords, "Regen, Eis am Hafen");
    assert_eq!(joined.days.len(), 6);
    assert!(!joined.own_title && everything(&outline, &input) == all);
    // Without a word of one of them there is no comma.
    change(&mut outline, &input, OutlineEdit::Join { chapter: first });
    assert_eq!(outline.chapters[HIKE].keywords, "Regen, Eis am Hafen");
}

#[test]
fn a_journey_and_a_group_become_a_journey() {
    for (first, kind) in [
        (SKI, ChapterKind::Journey),
        (SKI_AGAIN, ChapterKind::Journey),
        (RIDE, ChapterKind::Journey),
    ] {
        let (input, mut outline) = year();
        let kinds = [0, 1].map(|next| outline.chapters[first + next].kind);
        assert!(kinds.contains(&ChapterKind::Journey) && kinds.contains(&ChapterKind::Group));
        let chapter = id(&outline, first);
        change(&mut outline, &input, OutlineEdit::Join { chapter });
        assert_eq!(outline.chapters[first].kind, kind);
    }
    let (input, mut outline) = year();
    let chapter = id(&outline, HIKES);
    let from = date(9, 16);
    change(&mut outline, &input, OutlineEdit::Split { chapter, from });
    change(&mut outline, &input, OutlineEdit::Join { chapter });
    assert_eq!(outline.chapters[HIKES].kind, ChapterKind::Group);
}

#[test]
fn what_was_not_in_the_book_is_not_by_joining() {
    let (input, mut outline) = year();
    let chapter = id(&outline, SKI);
    let edit = OutlineEdit::TickChapter { chapter, on: false };
    change(&mut outline, &input, edit);
    change(&mut outline, &input, OutlineEdit::Join { chapter });
    let joined = &outline.chapters[SKI];
    let ticked: Vec<bool> = joined.days.iter().map(|day| day.ticked).collect();
    assert!(joined.ticked);
    assert_eq!(ticked, [false, false, true, true]);
}

#[test]
fn joined_keywords_have_to_have_room() {
    let (input, mut outline) = year();
    keywords(&mut outline, SKI, &"a".repeat(200));
    keywords(&mut outline, SKI_AGAIN, &"b".repeat(99));
    let edit = OutlineEdit::Join {
        chapter: id(&outline, SKI),
    };
    let error = refused(&outline, &input, edit);
    assert_eq!(error, OutlineEditError::TooLong { most: 300 });
}

#[test]
fn a_month_is_neither_joined_nor_split() {
    let (input, outline) = mixed();
    for edit in [
        OutlineEdit::Join {
            chapter: id(&outline, OCTOBER),
        },
        OutlineEdit::Join {
            chapter: id(&outline, OCTOBER - 1),
        },
        OutlineEdit::Split {
            chapter: id(&outline, DECEMBER),
            from: date(12, 4),
        },
    ] {
        assert_eq!(refused(&outline, &input, edit), OutlineEditError::Month);
    }
}

#[test]
fn a_chapter_is_split_before_a_day() {
    let (input, mut outline) = year();
    let all = everything(&outline, &input);
    let chapter = id(&outline, HIKES);
    outline.chapters[HIKES].title = "Emmas Gipfel".into();
    outline.chapters[HIKES].own_title = true;
    keywords(&mut outline, HIKES, "Nebel");
    let first_day = OutlineEdit::Split {
        chapter,
        from: date(9, 2),
    };
    let error = refused(&outline, &input, first_day);
    assert_eq!(error, OutlineEditError::OnlyDay);
    let from = date(9, 23);
    change(&mut outline, &input, OutlineEdit::Split { chapter, from });
    let [first, second] = &outline.chapters[HIKES..] else {
        panic!("there are not two");
    };
    assert_eq!((first.id, &*first.title), (chapter, "Emmas Gipfel"));
    assert_eq!((&*first.keywords, &*second.keywords), ("Nebel", ""));
    assert_eq!(dates(first), [date(9, 2), date(9, 9), date(9, 16)]);
    assert_eq!(dates(second), [date(9, 23)]);
    assert_eq!(&*second.title, "Zu Fuß, 23. September");
    assert!(second.id != chapter && !second.own_title);
    assert_eq!(second.kind, ChapterKind::Group);
    assert!(everything(&outline, &input) == all);
}

#[test]
fn a_part_has_an_id_nobody_has() {
    let (input, mut outline) = year();
    let chapter = id(&outline, HIKES);
    let from = date(9, 23);
    let split = |chapter| OutlineEdit::Split { chapter, from };
    change(&mut outline, &input, split(chapter));
    // The part gets another day and loses its own, which then is a part again.
    let part = id(&outline, HIKES + 1);
    let edit = OutlineEdit::Move {
        from: day_of(&outline, SKI, 0),
        to: Some(part),
    };
    change(&mut outline, &input, edit);
    change(&mut outline, &input, split(part));
    let mut ids: Vec<Uuid> = outline.chapters.iter().map(|c| c.id).collect();
    ids.sort_unstable();
    assert!(ids.is_sorted_by(|a, b| a < b));
}
