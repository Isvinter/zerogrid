//! The text of a chapter written anew, by models that are only played.

use std::cell::Cell;
use std::sync::mpsc;
use std::time::Duration;

use core_app::App;
use core_book::review::{Ground, Heights, Place as Named, PlaceKind, ReviewAsked};
use ollama_model::server::{Reply, Request, Server, says, sees, status};

use super::*;
use crate::book_models::tests::{helpful, ollama, settings};
use crate::making::What;

const HIKES: usize = 1;
const WRITTEN: &str = "Im September standen am Weg bald auch die Pilze, zu Fuß gut zu sehen.";
/// So long a test waits for what is to come at once.
const WAIT: Duration = Duration::from_secs(20);

/// Whether a request is for a text, not for one who reads it.
fn is_order(request: &Request) -> bool {
    request.body["response_format"].is_null() && request.body["logprobs"] != true
}

/// Writes this, and finds nothing wrong with what is written.
fn writes(text: &str) -> impl Fn(&Request) -> Reply + Send + 'static {
    let text = text.to_owned();
    move |request| {
        let format = request.body["response_format"].to_string();
        if format.contains("steht_da") {
            return says(r#"{"fehler":"","fehlt":"","steht_da":true}"#).into();
        }
        match is_order(request) {
            true => says(&text).into(),
            false => helpful(request),
        }
    }
}

/// Everything that was asked of the one that writes.
fn orders(server: &Server) -> Vec<String> {
    let sent = server.sent("/v1/chat/completions").into_iter();
    let sent = sent.filter(|body| body["response_format"].is_null());
    sent.map(|body| body["messages"].to_string()).collect()
}

impl Year {
    /// Made without models, with something to tell of the hikes.
    fn made_with_a_word(&self) -> Uuid {
        let id = self.composed();
        let words = OutlineEdit::Keywords {
            chapter: self.list(id).chapters[HIKES].id,
            keywords: "Pilze gesucht".to_owned(),
        };
        self.edit(id, words).unwrap();
        self.run(&self.begin(id), &PLAIN);
        id
    }

    fn use_model(&self, answer: impl Fn(&Request) -> Reply + Send + 'static) -> Server {
        let server = ollama(vec![("m", sees())], answer);
        let settings = settings(server.address());
        self.s.place.books.set_settings(&settings).unwrap();
        server
    }

    fn rewrite(
        &self,
        id: Uuid,
        chapter: usize,
        wish: Option<&str>,
    ) -> CommandResult<Option<String>> {
        let books = &self.s.place.books;
        let reviews = self.reviews();
        let text = reviews.rewrite(&self.sources(), books, id, chapter, wish);
        text.map(|rewritten| rewritten.text)
    }

    /// Lets the model begin with a text, does `then`, and lets its answer come.
    fn while_it_writes(&self, id: Uuid, then: impl FnOnce()) -> CommandResult<Option<String>> {
        let (asked, is_asked) = mpsc::channel();
        let (go_on, may_go) = mpsc::channel::<()>();
        let answer = writes(WRITTEN);
        let _server = self.use_model(move |request| {
            if is_order(request) {
                let _ = asked.send(());
                let _ = may_go.recv_timeout(WAIT);
            }
            answer(request)
        });
        std::thread::scope(|threads| {
            let text = threads.spawn(|| self.rewrite(id, HIKES, None));
            is_asked.recv_timeout(WAIT).unwrap();
            then();
            drop(go_on);
            text.join().unwrap()
        })
    }
}

#[test]
fn another_text_is_proposed_from_the_facts_and_stores_nothing() {
    needs_ffmpeg!();
    let year = Year::new();
    let id = year.made_with_a_word();
    let server = year.use_model(writes(WRITTEN));
    let before = year.files(id);
    assert_eq!(
        year.rewrite(id, HIKES, None).unwrap().as_deref(),
        Some(WRITTEN)
    );
    let wish = "Schreibe etwas zu den Pilzen";
    let text = year.rewrite(id, HIKES, Some(wish)).unwrap();
    assert_eq!(text.as_deref(), Some(WRITTEN));
    assert_eq!(year.files(id), before);
    let orders = orders(&server);
    assert!(orders.len() == 2 && orders[0].contains("Pilze gesucht"));
    assert!(!orders[0].contains(wish) && orders[1].contains(wish));
    // What nobody asked for is not told: no name of a tour, and not what a photo shows.
    for order in &orders {
        assert!(!order.contains("Geheim"), "{order}");
    }

    // Taken over it is the text of the user, and the next one is another.
    let take = json!({ "chapter_text": { "chapter": HIKES, "text": WRITTEN } });
    let open = year.change(id, take);
    assert_eq!(text_of(&open), (WRITTEN, true));
    assert_eq!(year.rewrite(id, HIKES, None).unwrap(), None);
}

fn text_of(open: &Value) -> (&str, bool) {
    let text = text(open, "c1", "text");
    (text["text"].as_str().unwrap(), text["own"] == true)
}

#[test]
fn an_older_book_is_told_anew_for_it() {
    needs_ffmpeg!();
    let year = Year::new();
    let id = year.made_with_a_word();
    year.as_then(id);
    let server = year.use_model(writes(WRITTEN));
    let before = year.files(id);
    assert_eq!(
        year.rewrite(id, HIKES, None).unwrap().as_deref(),
        Some(WRITTEN)
    );
    assert!(orders(&server)[0].contains("Pilze gesucht"));
    // Only a change keeps what it was told from.
    assert_eq!(year.files(id), before);
}

/// A town where the tours begin, which counts as home. It is called as a word that is in the
/// text: nothing else would object to that.
struct AtHome;

impl Ground for AtHome {
    fn places(&self, _: [f64; 2], _: f64) -> Vec<Named> {
        vec![Named {
            name: "Weg".into(),
            kind: PlaceKind::Town,
            at: [10.0, 20.0],
            ele: None,
        }]
    }

    fn heights(&self, _: u8, _: u32, _: u32) -> Option<Heights> {
        None
    }
}

#[test]
fn a_text_that_names_a_place_near_home_is_none() {
    needs_ffmpeg!();
    let year = Year::new();
    let id = year.made_with_a_word();
    let server = year.use_model(writes(WRITTEN));
    let before = year.files(id);
    let (reviews, from) = (year.reviews(), year.sources());
    let books = &year.s.place.books;
    let is_one_unread = Cell::new(false);
    let gather = |scope: Scope, asked: &ReviewAsked| {
        let gathered = from.gather(scope, asked, &year.s.place.dir)?;
        let gathered = gathered.on(AtHome);
        Ok(match is_one_unread.get() {
            true => gathered.with_one_unread(),
            false => gathered,
        })
    };
    let rewrite = |wish| {
        let of = reviews.rewrite_from((&from, &gather), books, id, HIKES, wish);
        json_of(of.unwrap())
    };
    assert_eq!(
        rewrite(None),
        json!({ "text": null, "home_unchecked": false })
    );
    assert!(!orders(&server).is_empty());
    // No wish brings it in either: who wants it there types it in.
    let asked = orders(&server).len();
    assert_eq!(
        rewrite(Some("Erwähne den Weg")),
        json!({ "text": null, "home_unchecked": false })
    );
    assert!(orders(&server).len() > asked);
    // Nobody stored it.
    assert_eq!(year.files(id), before);
    // Another place near home may be in the region that cannot be read.
    is_one_unread.set(true);
    assert_eq!(
        rewrite(None),
        json!({ "text": null, "home_unchecked": true })
    );

    // Without the maps nobody knows its name, and the user is told so.
    let unchecked = json!({ "text": WRITTEN, "home_unchecked": true });
    for are_there in [true, false] {
        if !are_there {
            year.spoil_maps();
        }
        let of = reviews.rewrite(&from, books, id, HIKES, None).unwrap();
        assert_eq!(json_of(of), unchecked);
    }
}

/// It would be told from less than there is.
#[test]
fn a_text_of_an_older_book_waits_for_the_values_of_the_tours() {
    needs_ffmpeg!();
    let year = Year::new();
    let id = year.made_with_a_word();
    let server = year.use_model(writes(WRITTEN));
    year.update();
    // What was kept has them.
    assert!(year.rewrite(id, HIKES, None).unwrap().is_some());
    year.as_then(id);
    let asked = orders(&server).len();
    assert_eq!(code(year.rewrite(id, HIKES, None)), "review_values_away");
    assert_eq!(orders(&server).len(), asked);
    year.refresh();
    assert!(year.rewrite(id, HIKES, None).unwrap().is_some());
}

#[test]
fn what_cannot_be_written_has_a_code() {
    needs_ffmpeg!();
    let year = Year::new();
    let (id, draft) = (year.made_with_a_word(), year.composed());
    let server = year.use_model(writes(WRITTEN));
    let refused = |chapter, wish| code(year.rewrite(id, chapter, wish));
    assert_eq!(refused(2, None), "review_no_text");
    assert_eq!(refused(3, None), "review_not_in_book");
    let long = "x".repeat(core_book::WISH_CHARS + 1);
    assert_eq!(refused(HIKES, Some(&long)), "wish_too_long");
    assert_eq!(code(year.rewrite(draft, 0, None)), "not_found");
    // The models have one thing to do at a time.
    let books = &year.s.place.books;
    let making = books.making();
    making.free().unwrap().begin(What::Book, Uuid::nil(), None);
    assert_eq!(refused(HIKES, None), "book_busy");
    making.end();
    let alone = books.alone();
    assert_eq!(refused(HIKES, None), "book_rewriting");
    drop(alone);
    assert!(server.sent("/v1/chat/completions").is_empty());
    assert!(year.rewrite(id, HIKES, None).unwrap().is_some());

    // It is there, and then it is not.
    let _server = year.use_model(|request| match is_order(request) {
        true => status(404),
        false => helpful(request),
    });
    let error = year.rewrite(id, HIKES, None).unwrap_err();
    assert_eq!(error.code, "model_gone");
    assert!(!format!("{error:?}").contains("secret"));
    let address = ollama(vec![], helpful).address();
    books.set_settings(&settings(address)).unwrap();
    assert_eq!(refused(HIKES, None), "ollama_silent");
    // All of them gave the place back.
    assert!(books.alone().is_some());
}

#[test]
fn while_a_text_is_written_the_book_can_be_changed_and_no_other_is_written() {
    needs_ffmpeg!();
    let year = Year::new();
    let id = year.made_with_a_word();
    let text = year.while_it_writes(id, || {
        assert_eq!(code(year.rewrite(id, HIKES, None)), "book_rewriting");
        assert!(year.s.place.books.is_busy());
        year.change(id, title("Für Oma"));
    });
    assert_eq!(text.unwrap().as_deref(), Some(WRITTEN));
    // Of a book that is gone nobody needs a text.
    let delete = || year.reviews().delete(year.scope(), id).unwrap();
    assert_eq!(code(year.while_it_writes(id, delete)), "not_found");
}

#[test]
fn it_can_be_stopped_by_its_account_only() {
    needs_ffmpeg!();
    let year = Year::new();
    let id = year.made_with_a_word();
    let reviews = year.reviews();
    // Nothing is written yet, and that is fine.
    reviews.stop_rewriting(NOBODY).unwrap();
    let of_others = || {
        reviews.stop_rewriting(KIM).unwrap();
        assert_eq!(code(reviews.stop_rewriting(Scope::Nobody)), "not_signed_in");
    };
    assert!(year.while_it_writes(id, of_others).unwrap().is_some());
    let stop = || reviews.stop_rewriting(NOBODY).unwrap();
    assert_eq!(
        code(year.while_it_writes(id, stop)),
        "review_rewrite_stopped"
    );
    // The next one is not stopped with it.
    assert!(year.while_it_writes(id, || {}).unwrap().is_some());
}

#[test]
fn another_account_never_gets_the_text() {
    needs_ffmpeg!();
    let year = Year::signed_in("reviews-rewrite");
    let id = year.made_with_a_word();
    let lock = || year.s.switch(App::lock);
    assert_eq!(code(year.while_it_writes(id, lock)), "account_changed");
    assert_eq!(code(year.rewrite(id, HIKES, None)), "not_signed_in");
    year.s.switch(|app| app.unlock(ALEX, PASSWORD));
    // It was stopped, and does not go on when its account is open again.
    let back = || {
        year.s.switch(App::lock);
        year.s.switch(|app| app.unlock(ALEX, PASSWORD));
    };
    assert_eq!(
        code(year.while_it_writes(id, back)),
        "review_rewrite_stopped"
    );
    refused::to_kim(&year, id);
    assert_eq!(code(year.rewrite(id, HIKES, None)), "not_found");
    fs::remove_dir_all(&year.s.place.dir).unwrap();
}
