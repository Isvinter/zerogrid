//! What a review has to do without, told in German.

use core_book::Problem;

/// How many of each.
#[derive(Default)]
pub struct Missing {
    /// Tours and flights that are damaged.
    pub unreadable: usize,
    /// Tours whose statistics were not made yet.
    pub without_values: usize,
    pub undated_tours: usize,
    /// Tours whose points are not on this computer.
    pub without_line: usize,
    /// Photo folders that are not connected.
    pub folders: usize,
    pub undated_photos: usize,
    /// Photos of tours and flights whose files are not here.
    pub files: usize,
    /// Voice notes nobody has written down.
    pub voice: usize,
}

impl Missing {
    /// Without names and paths.
    pub fn told(&self) -> Vec<String> {
        let own = [
            line(
                self.unreadable,
                "Aufzeichnung lässt sich nicht lesen und fehlt im Rückblick",
                "Aufzeichnungen lassen sich nicht lesen und fehlen im Rückblick",
            ),
            line(
                self.without_values,
                "Tour hat noch keine Werte und fehlt im Rückblick",
                "Touren haben noch keine Werte und fehlen im Rückblick",
            ),
            line(
                self.undated_tours,
                "Tour hat kein Datum und fehlt im Rückblick",
                "Touren haben kein Datum und fehlen im Rückblick",
            ),
            line(
                self.without_line,
                "Tour ist ohne ihre Strecke im Rückblick, die noch nicht auf diesem Rechner ist",
                "Touren sind ohne ihre Strecke im Rückblick, die noch nicht auf diesem Rechner ist",
            ),
            line(
                self.folders,
                "Fotoordner ist nicht angeschlossen, seine Fotos fehlen im Rückblick",
                "Fotoordner sind nicht angeschlossen, ihre Fotos fehlen im Rückblick",
            ),
            line(
                self.undated_photos,
                "Foto hat kein Datum und fehlt im Rückblick",
                "Fotos haben kein Datum und fehlen im Rückblick",
            ),
        ];
        // As a book tells them.
        let shared = [
            (self.files, Problem::MissingFiles(self.files)),
            (self.voice, Problem::NoTranscript(self.voice)),
        ];
        let shared = shared.into_iter().filter(|(n, _)| *n > 0);
        let shared = shared.map(|(_, problem)| problem.german());
        own.into_iter().flatten().chain(shared).collect()
    }
}

fn line(n: usize, one: &str, many: &str) -> Option<String> {
    let told = if n == 1 { one } else { many };
    (n > 0).then(|| format!("{n} {told}"))
}
