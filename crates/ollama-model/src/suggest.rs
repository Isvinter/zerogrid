//! Which model does what for a book, if the user chose none.

use crate::client::Model;

/// Each the first that is there and can do it.
const JUDGES: [&str; 2] = ["gemma4:31b", "mistral-small3.2"];
const WRITERS: [&str; 2] = ["muse-glimmer-1.5", "gemma4:31b"];

/// The names of the models for a book; `None`: there is none that can do it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Roles {
    pub judge: Option<String>,
    /// For captions too, so it sees.
    pub writer: Option<String>,
}

/// The first of its list that is there, else the largest that can do it. That a
/// model always thinks and so cannot judge is not known here: leave it out.
pub fn suggest(models: &[Model]) -> Roles {
    Roles {
        judge: best(models, &JUDGES, |m| m.sees && (m.writes || m.decides)),
        writer: best(models, &WRITERS, |m| m.sees && m.writes),
    }
}

fn best(models: &[Model], wanted: &[&str], can: impl Fn(&Model) -> bool) -> Option<String> {
    let best = |fit: &dyn Fn(&Model) -> Option<Fit>| {
        let those = models.iter().filter(|m| can(m));
        let those = those.filter_map(|m| Some(((fit(m)?, m.size), m)));
        those
            .max_by_key(|(key, _)| *key)
            .map(|(_, m)| m.name.clone())
    };
    let first = wanted.iter().find_map(|wanted| best(&|m| fit(m, wanted)));
    first.or_else(|| best(&|_| Some(Fit::Name)))
}

/// How well a model is the wanted one, the best last.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Fit {
    /// Some variant of that name, perhaps with a huge context.
    Name,
    /// What Ollama itself takes for a name without a tag.
    Latest,
    Exact,
}

/// `None`: another model. Without a tag, `wanted` means any of its name.
fn fit(model: &Model, wanted: &str) -> Option<Fit> {
    if model.name == wanted {
        return Some(Fit::Exact);
    }
    let (name, tag) = model.name.split_once(':')?;
    (name == wanted).then_some(match tag {
        "latest" => Fit::Latest,
        _ => Fit::Name,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `can`: `s`ees, `w`rites, `d`ecides.
    fn model(name: &str, can: &str, size: u64) -> Model {
        Model {
            name: name.into(),
            sees: can.contains('s'),
            writes: can.contains('w'),
            decides: can.contains('d'),
            size,
        }
    }

    fn roles(models: &[Model]) -> (Option<String>, Option<String>) {
        let Roles { judge, writer } = suggest(models);
        (judge, writer)
    }

    fn both(judge: &str, writer: &str) -> (Option<String>, Option<String>) {
        (Some(judge.into()), Some(writer.into()))
    }

    #[test]
    fn the_wanted_models_are_suggested_first() {
        let mut models = vec![
            model("huge:200b", "sw", 200),
            model("mistral-small3.2:24b", "sw", 15),
            model("gemma4:31b", "sw", 20),
            model("gemma4:e4b", "sw", 9),
            model("muse-glimmer-1.5:latest", "sw", 10),
        ];
        assert_eq!(
            roles(&models),
            both("gemma4:31b", "muse-glimmer-1.5:latest")
        );
        models.pop();
        assert_eq!(roles(&models), both("gemma4:31b", "gemma4:31b"));
        // Another size of it is not meant.
        models.remove(2);
        assert_eq!(roles(&models), both("mistral-small3.2:24b", "huge:200b"));
    }

    #[test]
    fn a_variant_never_takes_the_place_of_the_plain_model() {
        let plain = model("muse-glimmer-1.5:latest", "sw", 10);
        let long = model("muse-glimmer-1.5:512k", "sw", 11);
        let small = model("muse-glimmer-1.5:q4", "sw", 5);
        let exact = model("muse-glimmer-1.5", "sw", 1);
        let writer = |models: &[&Model]| {
            let there: Vec<Model> = models.iter().map(|&m| m.clone()).collect();
            let turned: Vec<Model> = there.iter().rev().cloned().collect();
            let found = suggest(&there).writer;
            assert_eq!(found, suggest(&turned).writer);
            found.unwrap()
        };
        assert_eq!(writer(&[&plain, &long]), plain.name);
        assert_eq!(writer(&[&plain, &long, &exact]), exact.name);
        assert_eq!(writer(&[&small, &long]), long.name);
        // Of the same size, as a variant that only has another context is.
        let same = Model { size: 10, ..long };
        assert_eq!(writer(&[&plain, &same]), plain.name);
        // One that cannot do it does not count.
        let blind = model("muse-glimmer-1.5:latest", "w", 10);
        assert_eq!(writer(&[&blind, &small]), small.name);
    }

    #[test]
    fn else_the_largest_that_can_do_it() {
        let models = [
            model("decides", "sd", 30),
            model("small", "sw", 5),
            model("big", "sw", 20),
            model("blind", "w", 90),
        ];
        assert_eq!(roles(&models), both("decides", "big"));
        // One of the list that cannot see does not count.
        let blind = [model("gemma4:31b", "w", 20), model("small", "sw", 5)];
        assert_eq!(roles(&blind), both("small", "small"));
    }

    #[test]
    fn nobody_is_suggested_who_cannot_do_it() {
        assert_eq!(roles(&[]), (None, None));
        assert_eq!(roles(&[model("blind", "w", 90)]), (None, None));
        let decider = [model("clef-flash", "sd", 30)];
        assert_eq!(roles(&decider), (Some("clef-flash".into()), None));
    }
}
