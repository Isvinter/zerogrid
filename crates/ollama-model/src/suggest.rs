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
    let largest = |is: &dyn Fn(&Model) -> bool| {
        let those = models.iter().filter(|m| can(m) && is(m));
        those.max_by_key(|m| m.size).map(|m| m.name.clone())
    };
    let first = wanted.iter().find_map(|wanted| largest(&|m| is(m, wanted)));
    first.or_else(|| largest(&|_| true))
}

/// Whether `wanted` means the model; without a tag it means any of its name.
fn is(model: &Model, wanted: &str) -> bool {
    let name = model.name.split_once(':').map_or(&*model.name, |(n, _)| n);
    model.name == wanted || name == wanted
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
