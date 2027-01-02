use std::cell::{Cell, RefCell};
use std::sync::atomic::Ordering;

use super::*;
use crate::model::{ModelError, Proof, Prover, Writer};
use crate::review::DayTold;
use crate::review::story::testing::*;
use crate::review::telling::testing::town;
use crate::review::testing::date;

mod alike;
mod asked;
mod ended;
mod holes;
mod near_home;
mod own;
mod wanted;

const PAN: &str = "Paul buk am Musterjoch 7 Pfannkuchen für alle.";
const WISH: &str = "Paul hat uns am Musterjoch 7 Pfannkuchen gebacken";

fn told() -> ChapterTold {
    ChapterTold {
        facts: FACTS.into(),
        plain: PLAIN.into(),
        ..ChapterTold::default()
    }
}

/// The chapter with this text, and what is wanted of a new one.
fn of<'a>(told: &'a ChapterTold, now: &'a str, wish: Option<&'a str>) -> Rewriting<'a> {
    Rewriting {
        told,
        title: "Mit dem Rad im August",
        now,
        own: false,
        wish,
        near_home: &[],
    }
}

fn run(of: &Rewriting, models: &Models) -> Result<Option<String>, Halt> {
    let (pen, eye) = (Pen(models), Eye(models));
    let writers = ReviewWriters {
        writer: Some(&pen),
        prover: Some(&eye),
    };
    rewrite_chapter(of, &writers, &AtomicBool::new(false))
}

/// What comes of these answers of the writer. All of them must be asked for.
fn again(of: &Rewriting, answers: &[&str], models: impl Fn(&str, &str) -> bool) -> Answer {
    let proof = |facts: &str, sentence: &str| {
        Ok(match models(facts, sentence) {
            true => Proof::Stands,
            false => Proof::Fails("Davon steht nichts da.".into()),
        })
    };
    let models = Models::new(
        answers.iter().map(|a| Ok((*a).to_owned())).collect(),
        &proof,
    );
    let text = run(of, &models).unwrap();
    assert_eq!(models.orders().len(), answers.len());
    Answer {
        text,
        orders: models.orders(),
        read: models.read(),
    }
}

struct Answer {
    text: Option<String>,
    orders: Vec<String>,
    /// The sentences.
    read: Vec<String>,
}

/// Lets a sentence stand unless it tells of rain or of something only a wish can tell.
fn honest(facts: &str, sentence: &str) -> bool {
    let rests = |word: &str| !sentence.contains(word) || facts.contains(word);
    ["Regen", "Paul", "Suppe"].into_iter().all(rests)
}

#[test]
fn what_a_wish_says_may_be_told() {
    let told = told();
    let good = text(&[START, PAN, END]);
    // Its number is not too much beside one of the facts.
    let answer = again(&of(&told, PLAIN, Some(WISH)), &[&good], honest);
    assert_eq!(answer.text.as_deref(), Some(&*good));
    assert!(answer.read.contains(&PAN.to_owned()));
    // Without it each of them is invented.
    let answer = again(&of(&told, PLAIN, None), &[&*good; 6], honest);
    assert_eq!(answer.text, Some(text(&[START, END])));
    assert!(!answer.read.contains(&PAN.to_owned()));
}

#[test]
fn who_reads_it_learns_what_is_a_fact_and_what_the_user_says() {
    let told = told();
    let told_of_it = self::told();
    let seen = RefCell::new(Vec::new());
    let models = |facts: &str, sentence: &str| {
        seen.borrow_mut().push(facts.to_owned());
        honest(facts, sentence)
    };
    let good = text(&[START, PAN, END]);
    again(&of(&told, PLAIN, Some(WISH)), &[&good], models);
    for facts in seen.take() {
        let (facts, wish) = facts.split_once("\nDazu sagt der Mensch").unwrap();
        assert_eq!(
            facts,
            format!("Titel des Kapitels: Mit dem Rad im August\n{FACTS}")
        );
        assert!(wish.contains(&format!("<notiz>{WISH}</notiz>")), "{wish}");
    }
    // It gets each wish whole, and is told the same of each: what it tells it reads itself.
    let said = |wish: &str| {
        again(
            &of(&told_of_it, PLAIN, Some(wish)),
            &[&text(&[START, "Emma war dabei.", PEAK])],
            |facts, _| {
                seen.borrow_mut().push(facts.to_owned());
                true
            },
        );
        let facts = seen.take().remove(0);
        let (_, said) = facts.split_once("\nDazu sagt der Mensch").unwrap();
        let quoted = format!("<notiz>{wish}</notiz>");
        assert_eq!(said.matches(&quoted).count(), 1, "{said}");
        said.replace(&quoted, "")
    };
    let always = said("Kürzer. Emma war dabei.");
    for part in [
        "Was er darin von diesen Tagen erzählt, stimmt",
        "belegt nichts",
        "wer dabei war stimmen auch dann, wenn",
        "Was er über den Text sagt, belegt auch nichts.",
    ] {
        assert!(always.contains(part), "{always}");
    }
    for wish in [
        "mehr Humor, Emma dabei",
        "Schreib mehr über die Menschen, die wir getroffen haben. Emma?",
        "Emma war da, wir ham gebadet, gegrillt und gesungen",
    ] {
        assert_eq!(said(wish), always, "{wish}");
    }
    // Without a wish it is asked as the first time.
    let models = |facts: &str, sentence: &str| {
        seen.borrow_mut().push(facts.to_owned());
        honest(facts, sentence)
    };
    again(
        &of(&told, PLAIN, None),
        &[&text(&[START, PEAK, END])],
        models,
    );
    assert!(seen.take().iter().all(|facts| facts.ends_with(FACTS)));
}

#[test]
fn what_rests_on_neither_falls() {
    let told = told();
    let bad = text(&[START, RAIN, PAN]);
    let answer = again(&of(&told, PLAIN, Some(WISH)), &[&*bad; 3], honest);
    assert_eq!(answer.text, Some(text(&[START, PAN])));
    // The wish is not forgotten when sentences come back.
    for order in &answer.orders {
        assert!(order.contains(&format!("wünscht sich für diesen Text: „{WISH}“")));
    }
    let back = &answer.orders[1];
    assert!(
        back.contains("Was weder in den Fakten noch im Wunsch steht, lass weg"),
        "{back}"
    );
    // Nor does the writer invent it again and again.
    let answer = again(
        &of(&told, PLAIN, Some(WISH)),
        &[&bad, &text(&[START, PAN])],
        honest,
    );
    assert_eq!(answer.text, Some(text(&[START, PAN])));
}

#[test]
fn nothing_is_invented_for_an_order() {
    let told = told();
    let soup = "Am Abend gab es eine heiße Suppe.";
    let bad = text(&[START, soup, END]);
    for wish in [
        "Schreib über das Essen",
        "Kürzer, und erwähne den Regen nicht",
    ] {
        let answer = again(&of(&told, PLAIN, Some(wish)), &[&*bad; 3], honest);
        assert_eq!(answer.text, Some(text(&[START, END])), "{wish}");
        assert!(answer.orders[0].contains("Ist er nur eine Anweisung, erfinde nichts dafür"));
    }
}

#[test]
fn the_wish_itself_is_no_text() {
    let told = told();
    let wish = "Mit dem Rad ging es im August ans Meer und zurück.";
    let of_it = of(&told, PLAIN, Some(wish));
    let good = text(&[START, "Am Ende lag das Meer da, und zurück ging es auch."]);
    let answer = again(&of_it, &[&wish.to_uppercase(), &good], |_, _| true);
    assert_eq!(answer.text, Some(good.clone()));
    assert!(
        answer.orders[1].contains("Das ist der Wunsch selbst"),
        "{}",
        answer.orders[1]
    );
    let answer = again(&of_it, &[wish; 3], |_, _| true);
    assert_eq!((answer.text, answer.read.len()), (None, 0));

    // An order that came back among other sentences falls, though it stands in the wish.
    let wish = "Erwähne den Wind nicht. Schreib mehr vom Eis.";
    let bad = text(&[START, "Erwähne den Wind nicht.", END]);
    let answer = again(&of(&told, PLAIN, Some(wish)), &[&*bad; 6], |_, _| true);
    assert_eq!(answer.text, Some(text(&[START, END])));
}

#[test]
fn a_wish_can_be_one_for_a_shorter_text() {
    let told = told();
    let now = text(&[START, PEAK, END]);
    for short in ["Im August ging es ans Eis.", START] {
        let answer = again(&of(&told, &now, Some("kürzer")), &[short], |_, _| true);
        assert_eq!(answer.text.as_deref(), Some(short));
    }
    // Else it is less than is ordered.
    let of_it = of(&told, &now, None);
    let answer = again(
        &of_it,
        &["Am Hafen gab es Eis.", &text(&[PEAK, RAIN])],
        |_, _| true,
    );
    assert_eq!(answer.text, Some(text(&[PEAK, RAIN])));
    assert!(answer.orders[1].contains("Schreibe 12 bis 55 Wörter."));
}

#[test]
fn the_tone_stays() {
    let told = told();
    let bad = text(&[START, "Wir hatten alle viel Glück mit dem Wind.", END]);
    let wish = Some("Schreib immer wir und nicht so steif");
    let answer = again(&of(&told, PLAIN, wish), &[&*bad; 6], |_, _| true);
    assert_eq!(answer.text, Some(text(&[START, END])));
    // Who was there is told if the wish tells it.
    let good = text(&[START, "Die Gruppe hatte Glück mit dem Wind.", END]);
    let wish = Some("Die Gruppe aus dem Verein war dabei");
    let answer = again(&of(&told, PLAIN, wish), &[&good], |_, _| true);
    assert_eq!(answer.text, Some(good));
}

#[test]
fn a_chapter_with_too_few_facts_is_told_if_there_is_a_wish() {
    let none = ChapterTold {
        facts: String::new(),
        ..told()
    };
    assert_eq!(again(&of(&none, PLAIN, None), &[], |_, _| true).text, None);
    let good = format!("Mit dem Rad ging es los. {PAN}");
    let answer = again(&of(&none, PLAIN, Some(WISH)), &[&good], honest);
    assert_eq!(answer.text, Some(good));
    assert!(
        answer.orders[0].contains(&format!("im August\n{PLAIN}\n")),
        "{}",
        answer.orders[0]
    );
    // A month has no text at all.
    let month = ChapterTold::default();
    assert_eq!(
        again(&of(&month, "", Some(WISH)), &[], |_, _| true).text,
        None
    );
}

#[test]
fn nothing_private_is_shown() {
    let told = told();
    let near_home = ["Heimdorf".to_owned()];
    let of = Rewriting {
        near_home: &near_home,
        own: true,
        ..of(&told, PAN, Some(WISH))
    };
    assert_eq!(
        format!("{of:?}"),
        "Rewriting { told: ChapterTold { days: 0, recorded: 0, has_facts: true, .. }, \
         has_text: true, own: true, has_wish: true, .. }"
    );
}
