//! What the user wants of a text that is written again.

use super::{one_line, without_marks};
use crate::checks;

/// On one line and without what could end it in an order; empty if nothing. Its words are
/// the user's own. It has no `Debug`, as it is private.
pub(crate) struct Wish(String);

impl Wish {
    pub fn of(wish: Option<&str>) -> Self {
        let wish = without_quotes(&one_line(&without_marks(wish.unwrap_or_default())));
        let says = wish.contains(char::is_alphanumeric);
        Wish(if says { wish } else { String::new() })
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn said(&self) -> &str {
        &self.0
    }

    /// The end of an order; `may` says what the wish allows.
    pub fn told(&self, may: &str) -> String {
        if self.0.is_empty() {
            return String::new();
        }
        format!(
            "\n\nDer Mensch, dem das Buch gehört, wünscht sich für diesen Text: „{}“ {may} \
             Kürzer als verlangt darf der Text sein, länger nicht. Der Ton bleibt.",
            self.0
        )
    }

    /// The text, unless it is only the wish itself: that is no text for a book.
    pub fn not_repeated(&self, text: String) -> Result<String, String> {
        if !self.0.is_empty() && checks::same(&text, &self.0) {
            return Err(checks::REPEATED.into());
        }
        Ok(text)
    }

    /// `known` and the wish, one below the other as in [`Material`](super::Material).
    pub fn with(&self, known: &str) -> String {
        format!("{known}\n{}", self.0)
    }
}

/// So that a text cannot end the quotation it stands in.
pub(crate) fn without_quotes(text: &str) -> String {
    text.replace(['„', '“', '”', '‟', '«', '»', '"'], "'")
}
