//! What the user hears of the steps of a run, and how long each took.

use std::io::Stdout;
use std::sync::{Mutex, Once, PoisonError};
use std::time::{Duration, Instant};

use core_book::Stage;

use crate::progress::Progress;
use crate::say;

/// What is shown while photos are copied and models work.
pub fn name_of(stage: Stage) -> &'static str {
    match stage {
        Stage::Photos => "Sehe die Fotos an",
        Stage::Judge => "Bewerte die Fotos",
        Stage::Captions => "Schreibe Unterschriften",
        Stage::Texts => "Schreibe Texte",
    }
}

/// Before the first request to a model.
pub fn tell_loading() {
    say("Ollama muss das Modell vielleicht erst laden, dann dauert der Anfang etwas.");
}

/// How long each step took, in their order.
#[derive(Default)]
pub struct Times(Vec<(&'static str, Duration)>);

impl Times {
    pub fn add(&mut self, step: &'static str, since: Instant) {
        self.0.push((step, since.elapsed()));
    }

    pub fn tell(&self) {
        say("Gedauert hat es:");
        for (step, took) in &self.0 {
            let seconds = format!("{:.1} s", took.as_secs_f32()).replace('.', ",");
            say(&format!("  {step}: {seconds}"));
        }
    }
}

/// Listens to a calendar or a review while it is made.
pub struct Listener<'a> {
    progress: &'a Progress<Stdout>,
    loading: Once,
    since: Instant,
    /// When the copying, the judging and the writing were first and last heard of.
    heard: Mutex<[Option<(Instant, Instant)>; 3]>,
}

impl<'a> Listener<'a> {
    pub fn new(progress: &'a Progress<Stdout>) -> Self {
        Listener {
            progress,
            loading: Once::new(),
            since: Instant::now(),
            heard: Mutex::default(),
        }
    }

    pub fn hear(&self, stage: Stage, n: usize, all: usize) {
        if stage != Stage::Photos {
            self.loading.call_once(tell_loading);
        }
        let at = match stage {
            Stage::Photos => 0,
            Stage::Judge => 1,
            Stage::Captions | Stage::Texts => 2,
        };
        let now = Instant::now();
        let mut heard = self.heard.lock().unwrap_or_else(PoisonError::into_inner);
        heard[at] = Some((heard[at].map_or(now, |(first, _)| first), now));
        drop(heard);
        self.progress.show(name_of(stage), n, all);
    }

    /// Ends the line of the progress and adds how long each step took.
    pub fn end(self, times: &mut Times) {
        self.progress.end();
        let heard = self.heard.into_inner();
        let [photos, marks, texts] = heard.unwrap_or_else(PoisonError::into_inner);
        let last = |heard: Option<(Instant, Instant)>| heard.map(|(_, last)| last);
        let chosen = texts.map_or_else(Instant::now, |(first, _)| first);
        let mut before = self.since;
        for (step, end) in [
            ("Kopieren und Messen", last(photos)),
            ("Bewerten", last(marks)),
            ("Auswählen und Verteilen", Some(chosen)),
            ("Texte schreiben", last(texts)),
        ] {
            if let Some(end) = end {
                times.0.push((step, end - before));
                before = end;
            }
        }
    }
}
