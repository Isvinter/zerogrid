//! Stopped while the texts are written and read, and gone on with later.

use super::*;

/// Its answers depend on what it is asked alone, so that they are the same whenever it
/// is asked. It stops the work with the answer number `last`.
struct Steady<'a> {
    log: Log,
    stop: &'a AtomicBool,
    last: usize,
}

impl Steady<'_> {
    fn asked(&self, who: char, what: &str) {
        let mut log = self.log.borrow_mut();
        log.push((who, what.to_owned()));
        self.stop.store(log.len() == self.last, Ordering::Relaxed);
    }
}

impl Writer for Steady<'_> {
    fn write(&self, order: &str, _: Option<&[u8]>) -> Result<String, ModelError> {
        self.asked('w', order);
        let other = RAIN.replace("leiser", "starker");
        Ok(match order {
            // The first chapter gets worse from turn to turn.
            _ if order.contains("starker") => text(&[RAIN, THERE, END]),
            _ if order.contains("leiser") && !order.contains("September") => {
                text(&[&other, THERE, END])
            }
            _ if order.contains("leiser") => text(&[START, PEAK, END]),
            _ => text(&[START, RAIN, END]),
        })
    }
}

impl Prover for Steady<'_> {
    fn proves(&self, facts: &str, sentence: &str) -> Result<Proof, ModelError> {
        self.asked('p', sentence);
        no_rain(facts, sentence)
    }
}

type Asked = Vec<(char, String)>;

/// Goes on from `kept`, the file a run left, until the answer number `last`; 0: to the
/// end. Then `kept` is what this run left.
fn go_on(kept: &mut String, last: usize) -> (Result<Vec<String>, Halt>, Asked) {
    let stop = AtomicBool::new(false);
    let models = Steady {
        log: Log::default(),
        stop: &stop,
        last,
    };
    let writers = ReviewWriters {
        writer: Some(&models),
        prover: Some(&models),
    };
    let mut second = subject(2);
    second.title = "Mit dem Rad im September".into();
    let mut done: ChapterTexts = serde_json::from_str(kept).unwrap();
    let file = RefCell::new(kept);
    let run = TextRun {
        progress: &|_, n, all| assert!(n <= all, "{n} of {all}"),
        keep: &|done| {
            **file.borrow_mut() = serde_json::to_string(done).unwrap();
            Ok(())
        },
        stop: &stop,
        on_gone: OnGone::Stop,
    };
    let told = write_all(&[subject(1), second], &writers, &mut done, &run);
    let told = told.map(|(texts, problems)| {
        assert_eq!(problems, Vec::<String>::new());
        texts
    });
    (told, models.log.into_inner())
}

#[test]
fn stopped_at_any_answer_it_asks_no_more_and_tells_the_same() {
    let (whole, asked) = go_on(&mut "{}".to_owned(), 0);
    let whole = whole.unwrap();
    // Of the first the best text is that of its first turn.
    assert_eq!(whole, [text(&[START, END]), text(&[START, PEAK, END])]);
    let who: String = asked.iter().map(|(who, _)| who).collect();
    assert_eq!(who, "wwppppppwwppw");
    let in_order = |mut asked: Asked| {
        asked.sort();
        asked
    };
    let asked = in_order(asked);
    for last in 1..asked.len() {
        let mut kept = "{}".to_owned();
        let (halted, before) = go_on(&mut kept, last);
        assert!(matches!(halted, Err(Halt::Stopped)), "{last}: {halted:?}");
        assert_eq!(before.len(), last);
        let (told, after) = go_on(&mut kept, 0);
        assert_eq!(told.unwrap(), whole, "{last}");
        assert_eq!(in_order([before, after].concat()), asked, "{last}");
    }
    // Also stopped again and again.
    let (mut kept, mut all) = ("{}".to_owned(), Vec::new());
    loop {
        let (told, asked) = go_on(&mut kept, 1);
        all.extend(asked);
        if let Ok(told) = told {
            assert_eq!(told, whole);
            break;
        }
    }
    assert_eq!(in_order(all), asked);
}

#[test]
fn what_was_found_with_other_facts_does_not_count() {
    let mut kept = "{}".to_owned();
    // The first chapter is in its second turn, and START stood in the first.
    go_on(&mut kept, 11).0.unwrap_err();
    let mut done: ChapterTexts = serde_json::from_str(&kept).unwrap();
    done.remove(&Uuid::from_u128(2));
    let mut other = subject(1);
    other.facts.push_str("\n5. August: Musterkogel");
    let good = text(&[START, PEAK, END]);
    let models = Models::new(vec![Ok(good.clone())], &no_rain);
    let outcome = play(&[other], &models, true, OnGone::Stop, &mut done).unwrap();
    // All of the text that is there is read anew, and nothing of an earlier one stands.
    assert_eq!(outcome.texts, [good]);
    assert!(models.read().contains(&END.to_owned()));
    assert_eq!(models.orders().len(), 1);
}
