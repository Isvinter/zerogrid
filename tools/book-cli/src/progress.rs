//! How far the work is, in one line of the terminal for each step.

use std::io::{IsTerminal, Stdout, Write};
use std::sync::{Mutex, PoisonError};

/// Can be shared, as several threads copy photos.
pub struct Progress<W>(Mutex<Lines<W>>);

struct Lines<W> {
    /// `None` if nobody watches.
    out: Option<W>,
    /// The step whose line has not ended.
    open: Option<&'static str>,
}

impl Progress<Stdout> {
    pub fn of_this_terminal() -> Self {
        let out = std::io::stdout();
        Progress::to(out.is_terminal().then_some(out))
    }
}

impl<W: Write> Progress<W> {
    fn to(out: Option<W>) -> Self {
        Progress(Mutex::new(Lines { out, open: None }))
    }

    pub fn show(&self, step: &'static str, done: usize, all: usize) {
        self.lines(|lines| {
            if lines.open.is_some_and(|open| open != step) {
                lines.end();
            }
            lines.open = Some(step);
            lines.write(&format!("\r{step}: {done} von {all}"));
            if done == all {
                lines.end();
            }
        });
    }

    /// Ends the line of a step that stopped before all was done.
    pub fn end(&self) {
        self.lines(Lines::end);
    }

    fn lines(&self, change: impl FnOnce(&mut Lines<W>)) {
        change(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner));
    }
}

impl<W: Write> Lines<W> {
    fn end(&mut self) {
        if self.open.take().is_some() {
            self.write("\n");
        }
    }

    fn write(&mut self, text: &str) {
        if let Some(out) = &mut self.out {
            let _ = out.write_all(text.as_bytes());
            let _ = out.flush();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_step_has_a_line_that_ends() {
        let progress = Progress::to(Some(Vec::new()));
        progress.end();
        progress.show("A", 1, 2);
        progress.show("A", 2, 2);
        progress.end();
        progress.show("B", 1, 3);
        // B stopped.
        progress.show("C", 1, 2);
        progress.end();
        let shown = progress.0.into_inner().unwrap().out.unwrap();
        assert_eq!(
            String::from_utf8(shown).unwrap(),
            "\rA: 1 von 2\rA: 2 von 2\n\rB: 1 von 3\n\rC: 1 von 2\n"
        );
    }
}
