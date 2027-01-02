//! What the user hears of the photos that are kept out of a book, a calendar or a review.

use crate::model::Kind;
use crate::select::Judgement;

/// How many photos were kept out, by the cause.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct KeptOut {
    /// A model says that they are none for a book, or their words do.
    pub unsuitable: usize,
    /// The model was asked about them and gave no answer that can be used: it may well
    /// refuse one for just those that are none for a book.
    pub refused: usize,
    /// They show much the same as one of the others.
    pub alike: usize,
    /// They show much the same as one that is none for a book and that the user took out.
    pub alike_to_taken_out: usize,
}

impl KeptOut {
    /// Counts one that has this in [`crate::Done::marks`].
    pub fn count(&mut self, mark: Option<Option<Judgement>>) {
        match mark {
            Some(None) => self.refused += 1,
            Some(Some(mark)) if mark.kind == Kind::Unsuitable => self.unsuitable += 1,
            _ => self.alike += 1,
        }
    }

    /// German lines without a full stop, and without a name.
    pub fn german(self) -> Vec<String> {
        let told = |count: usize, one: &str, many: &str| match count {
            0 => None,
            1 => Some(format!("1 Foto {one}")),
            n => Some(format!("{n} Fotos {many}")),
        };
        let lines = [
            told(
                self.unsuitable,
                "ist ungeeignet und bleibt draußen (Bildschirmfotos, Buchseiten, Intimes)",
                "sind ungeeignet und bleiben draußen (Bildschirmfotos, Buchseiten, Intimes)",
            ),
            told(
                self.refused,
                "konnte das Modell nicht beurteilen, es bleibt draußen",
                "konnte das Modell nicht beurteilen, sie bleiben draußen",
            ),
            told(
                self.alike,
                "zeigt fast dasselbe wie eines davon und bleibt auch draußen",
                "zeigen fast dasselbe wie eines davon und bleiben auch draußen",
            ),
            // None of the lines above tells of that one.
            told(
                self.alike_to_taken_out,
                "zeigt fast dasselbe wie eines, das ungeeignet schien und herausgenommen ist, \
                    und bleibt auch draußen",
                "zeigen fast dasselbe wie eines, das ungeeignet schien und herausgenommen ist, \
                    und bleiben auch draußen",
            ),
        ];
        lines.into_iter().flatten().collect()
    }

    /// The same as sentences.
    pub fn sentences(self) -> impl Iterator<Item = String> {
        self.german().into_iter().map(|line| format!("{line}."))
    }
}

/// What the user hears if no model saw so many of the printed photos, and no words tell
/// what is on them; without a full stop.
pub fn unchecked(count: usize) -> Option<String> {
    let photos = match count {
        0 => return None,
        1 => "1 Foto".to_owned(),
        n => format!("{n} Fotos"),
    };
    Some(format!(
        "{photos} hat niemand geprüft: Sieh nach, ob etwas dabei ist, das nicht hineingehört"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_cause_is_told_with_its_number() {
        assert!(KeptOut::default().german().is_empty());
        let mut out = KeptOut::default();
        out.count(Some(Some(Judgement::new(9.0, Kind::Unsuitable))));
        out.count(Some(None));
        for mark in [None, Some(Some(Judgement::new(9.0, Kind::People)))] {
            out.count(mark);
        }
        out.alike_to_taken_out = 1;
        assert_eq!(
            out.german(),
            [
                "1 Foto ist ungeeignet und bleibt draußen (Bildschirmfotos, Buchseiten, Intimes)",
                "1 Foto konnte das Modell nicht beurteilen, es bleibt draußen",
                "2 Fotos zeigen fast dasselbe wie eines davon und bleiben auch draußen",
                "1 Foto zeigt fast dasselbe wie eines, das ungeeignet schien und \
                    herausgenommen ist, und bleibt auch draußen",
            ]
        );
        out.refused = 3;
        let told: Vec<String> = out.sentences().collect();
        assert_eq!(
            told[1],
            "3 Fotos konnte das Modell nicht beurteilen, sie bleiben draußen."
        );
    }

    #[test]
    fn what_nobody_looked_at_is_told() {
        assert_eq!(unchecked(0), None);
        assert!(unchecked(1).unwrap().starts_with("1 Foto hat niemand"));
        assert!(unchecked(2).unwrap().starts_with("2 Fotos hat niemand"));
    }
}
