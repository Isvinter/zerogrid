//! Body data of a person for the energy estimate: sex, birth year, height, bike
//! weight and a weight history. The `Debug` output of every type here shows no
//! values (body data must not reach logs).

use std::cmp::Ordering;
use std::fmt;

use serde::{Deserialize, Serialize};

/// Sex for the basal metabolic rate.
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sex {
    Female,
    Male,
    Unspecified,
}

impl fmt::Debug for Sex {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Sex(..)")
    }
}

impl Sex {
    fn rank(self) -> u8 {
        match self {
            Sex::Female => 0,
            Sex::Male => 1,
            Sex::Unspecified => 2,
        }
    }
}

/// A body weight that is valid from a day on.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct WeightEntry {
    /// Local midnight of the day the weight is valid from.
    pub from_ms: i64,
    pub kg: f64,
    /// Time of the last change, decides in a merge.
    pub changed_ms: i64,
}

impl fmt::Debug for WeightEntry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WeightEntry").finish_non_exhaustive()
    }
}

fn default_bike_kg() -> f64 {
    14.0
}

/// The body data of one account.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct BodyProfile {
    pub sex: Sex,
    pub birth_year: Option<i32>,
    pub height_cm: Option<f64>,
    #[serde(default = "default_bike_kg")]
    pub bike_kg: f64,
    /// Time of the last change of the four fields above.
    #[serde(default)]
    pub fields_changed_ms: i64,
    /// Sorted by `from_ms`, one entry per `from_ms`.
    #[serde(default)]
    pub weights: Vec<WeightEntry>,
}

impl fmt::Debug for BodyProfile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BodyProfile").finish_non_exhaustive()
    }
}

/// What a person types in: the profile fields and the weight of today.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct BodyFields {
    pub sex: Sex,
    pub birth_year: Option<i32>,
    pub height_cm: Option<f64>,
    pub bike_kg: f64,
    pub weight_kg: Option<f64>,
}

impl fmt::Debug for BodyFields {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BodyFields").finish_non_exhaustive()
    }
}

/// A field out of range; names the field, never the value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum BodyError {
    #[error("birth year out of range")]
    BirthYear,
    #[error("height out of range")]
    Height,
    #[error("weight out of range")]
    Weight,
    #[error("bike weight out of range")]
    Bike,
    #[error("extra load out of range")]
    ExtraLoad,
}

impl Default for BodyProfile {
    fn default() -> Self {
        Self::new()
    }
}

impl BodyProfile {
    pub fn new() -> Self {
        BodyProfile {
            sex: Sex::Unspecified,
            birth_year: None,
            height_cm: None,
            bike_kg: default_bike_kg(),
            fields_changed_ms: 0,
            weights: Vec::new(),
        }
    }

    /// Birth year, height and a weight are known.
    pub fn is_complete(&self) -> bool {
        self.birth_year.is_some() && self.height_cm.is_some() && !self.weights.is_empty()
    }

    /// The weight valid on the day of `start_ms`: the last entry not after it,
    /// the first entry before all of them or without a time.
    pub fn weight_at(&self, start_ms: Option<i64>) -> Option<f64> {
        let first = self.weights.first()?;
        let Some(t) = start_ms else {
            return Some(first.kg);
        };
        let entry = self
            .weights
            .iter()
            .rev()
            .find(|w| w.from_ms <= t)
            .unwrap_or(first);
        Some(entry.kg)
    }

    /// Takes over the fields. A weight that differs from the one valid today
    /// becomes the entry for `today_start_ms` (replacing one of that day). No
    /// weight leaves the history unchanged. Nothing changes on an error.
    pub fn apply(
        &mut self,
        fields: &BodyFields,
        today_start_ms: i64,
        now_ms: i64,
        this_year: i32,
    ) -> Result<(), BodyError> {
        if let Some(y) = fields.birth_year
            && !(1900..=this_year).contains(&y)
        {
            return Err(BodyError::BirthYear);
        }
        if let Some(h) = fields.height_cm
            && !(80.0..=250.0).contains(&h)
        {
            return Err(BodyError::Height);
        }
        if let Some(w) = fields.weight_kg
            && !(20.0..=300.0).contains(&w)
        {
            return Err(BodyError::Weight);
        }
        if !(0.0..=50.0).contains(&fields.bike_kg) {
            return Err(BodyError::Bike);
        }

        if self.sex != fields.sex
            || self.birth_year != fields.birth_year
            || self.height_cm != fields.height_cm
            || self.bike_kg != fields.bike_kg
        {
            self.sex = fields.sex;
            self.birth_year = fields.birth_year;
            self.height_cm = fields.height_cm;
            self.bike_kg = fields.bike_kg;
            self.fields_changed_ms = now_ms;
        }

        if let Some(kg) = fields.weight_kg
            && self.weight_at(Some(today_start_ms)) != Some(kg)
        {
            let entry = WeightEntry {
                from_ms: today_start_ms,
                kg,
                changed_ms: now_ms,
            };
            match self
                .weights
                .binary_search_by_key(&today_start_ms, |w| w.from_ms)
            {
                Ok(i) => self.weights[i] = entry,
                Err(i) => self.weights.insert(i, entry),
            }
        }
        Ok(())
    }

    /// Union of two states: per `from_ms` the entry with the larger
    /// `changed_ms`, the four fields from the state changed later. Commutative
    /// and idempotent (ties are broken by the values themselves).
    pub fn merged(&self, other: &BodyProfile) -> BodyProfile {
        let mut weights: Vec<WeightEntry> = Vec::new();
        for w in self.weights.iter().chain(&other.weights) {
            match weights.iter_mut().find(|x| x.from_ms == w.from_ms) {
                Some(x) => {
                    if w.changed_ms > x.changed_ms
                        || (w.changed_ms == x.changed_ms
                            && w.kg.total_cmp(&x.kg) == Ordering::Greater)
                    {
                        *x = w.clone();
                    }
                }
                None => weights.push(w.clone()),
            }
        }
        weights.sort_by_key(|w| w.from_ms);

        let fields_win = |a: &BodyProfile, b: &BodyProfile| -> bool {
            a.fields_changed_ms
                .cmp(&b.fields_changed_ms)
                .then_with(|| a.sex.rank().cmp(&b.sex.rank()))
                .then_with(|| a.birth_year.cmp(&b.birth_year))
                .then_with(|| cmp_opt(a.height_cm, b.height_cm))
                .then_with(|| a.bike_kg.total_cmp(&b.bike_kg))
                == Ordering::Greater
        };
        let base = if fields_win(other, self) { other } else { self };
        BodyProfile {
            sex: base.sex,
            birth_year: base.birth_year,
            height_cm: base.height_cm,
            bike_kg: base.bike_kg,
            fields_changed_ms: self.fields_changed_ms.max(other.fields_changed_ms),
            weights,
        }
    }

    /// The weight history put in order: sorted by `from_ms`, one entry per
    /// `from_ms` (the one with the larger `changed_ms` wins, ties by weight).
    /// For a profile read from storage or a server that may be unordered.
    pub fn normalized(mut self) -> BodyProfile {
        let mut weights: Vec<WeightEntry> = Vec::new();
        for w in std::mem::take(&mut self.weights) {
            match weights.iter_mut().find(|x| x.from_ms == w.from_ms) {
                Some(x) => {
                    if w.changed_ms > x.changed_ms
                        || (w.changed_ms == x.changed_ms
                            && w.kg.total_cmp(&x.kg) == Ordering::Greater)
                    {
                        *x = w;
                    }
                }
                None => weights.push(w),
            }
        }
        weights.sort_by_key(|w| w.from_ms);
        self.weights = weights;
        self
    }

    /// The fields as shown to the person; the weight is the one valid today
    /// (the latest entry).
    pub fn fields(&self) -> BodyFields {
        BodyFields {
            sex: self.sex,
            birth_year: self.birth_year,
            height_cm: self.height_cm,
            bike_kg: self.bike_kg,
            weight_kg: self.weights.last().map(|w| w.kg),
        }
    }
}

fn cmp_opt(a: Option<f64>, b: Option<f64>) -> Ordering {
    match (a, b) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Less,
        (Some(_), None) => Ordering::Greater,
        (Some(x), Some(y)) => x.total_cmp(&y),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;

    const DAY: i64 = 86_400_000;

    fn fields(weight: Option<f64>) -> BodyFields {
        BodyFields {
            sex: Sex::Female,
            birth_year: Some(1985),
            height_cm: Some(168.0),
            bike_kg: 14.0,
            weight_kg: weight,
        }
    }

    fn profile_with(weights: &[(i64, f64)]) -> BodyProfile {
        let mut p = BodyProfile::new();
        p.weights = weights
            .iter()
            .map(|&(from_ms, kg)| WeightEntry {
                from_ms,
                kg,
                changed_ms: from_ms,
            })
            .collect();
        p
    }

    #[test]
    fn normalized_sorts_and_keeps_the_later_change_per_day() {
        let entry = |from_ms, kg, changed_ms| WeightEntry {
            from_ms,
            kg,
            changed_ms,
        };
        let mut p = BodyProfile::new();
        p.weights = vec![
            entry(20 * DAY, 60.0, 5),
            entry(10 * DAY, 64.0, 1),
            entry(20 * DAY, 61.0, 9),
            entry(10 * DAY, 65.0, 0),
        ];
        let n = p.normalized();
        let got: Vec<(i64, f64)> = n.weights.iter().map(|w| (w.from_ms, w.kg)).collect();
        assert_eq!(got, [(10 * DAY, 64.0), (20 * DAY, 61.0)]);
    }

    #[test]
    fn weight_before_first_entry_is_first() {
        let p = profile_with(&[(10 * DAY, 64.0), (20 * DAY, 60.0)]);
        assert_eq!(p.weight_at(Some(5 * DAY)), Some(64.0));
        assert_eq!(p.weight_at(None), Some(64.0));
        assert_eq!(BodyProfile::new().weight_at(Some(0)), None);
    }

    #[test]
    fn weight_follows_the_day() {
        let p = profile_with(&[(10 * DAY, 64.0), (20 * DAY, 60.0)]);
        assert_eq!(p.weight_at(Some(10 * DAY)), Some(64.0));
        assert_eq!(p.weight_at(Some(20 * DAY - 1)), Some(64.0));
        assert_eq!(p.weight_at(Some(20 * DAY)), Some(60.0));
        assert_eq!(p.weight_at(Some(99 * DAY)), Some(60.0));
    }

    #[test]
    fn second_entry_on_a_day_replaces() {
        let mut p = BodyProfile::new();
        p.apply(&fields(Some(64.0)), 10 * DAY, 10 * DAY + 5, 2026)
            .unwrap();
        p.apply(&fields(Some(63.0)), 10 * DAY, 10 * DAY + 9, 2026)
            .unwrap();
        assert_eq!(p.weights.len(), 1);
        assert_eq!(p.weights[0].kg, 63.0);
        assert_eq!(p.weights[0].changed_ms, 10 * DAY + 9);
    }

    #[test]
    fn same_weight_adds_no_entry() {
        let mut p = BodyProfile::new();
        p.apply(&fields(Some(64.0)), 10 * DAY, 10 * DAY, 2026)
            .unwrap();
        p.apply(&fields(Some(64.0)), 20 * DAY, 20 * DAY, 2026)
            .unwrap();
        assert_eq!(p.weights.len(), 1);
        p.apply(&fields(None), 30 * DAY, 30 * DAY, 2026).unwrap();
        assert_eq!(p.weights.len(), 1);
        assert_eq!(p.fields_changed_ms, 10 * DAY);
        assert!(p.is_complete());
        assert_eq!(p.fields().weight_kg, Some(64.0));
    }

    #[test]
    fn apply_refuses_out_of_range() {
        let mut p = BodyProfile::new();
        let check = |f: BodyFields, e: BodyError, p: &mut BodyProfile| {
            assert_eq!(p.apply(&f, 0, 0, 2026), Err(e));
        };
        let mut f = fields(Some(64.0));
        f.birth_year = Some(1899);
        check(f.clone(), BodyError::BirthYear, &mut p);
        f.birth_year = Some(2027);
        check(f, BodyError::BirthYear, &mut p);
        for h in [79.9, 250.1] {
            let mut f = fields(Some(64.0));
            f.height_cm = Some(h);
            check(f, BodyError::Height, &mut p);
        }
        for w in [19.9, 300.1] {
            check(fields(Some(w)), BodyError::Weight, &mut p);
        }
        for b in [-0.1, 50.1] {
            let mut f = fields(Some(64.0));
            f.bike_kg = b;
            check(f, BodyError::Bike, &mut p);
        }
        assert_eq!(p, BodyProfile::new());
        let mut f = fields(Some(20.0));
        f.birth_year = Some(2026);
        f.height_cm = Some(80.0);
        f.bike_kg = 50.0;
        assert!(p.apply(&f, 0, 0, 2026).is_ok());
        assert_eq!(BodyError::Weight.to_string(), "weight out of range");
    }

    fn state(fields_ms: i64, height: f64, weights: &[(i64, f64, i64)]) -> BodyProfile {
        BodyProfile {
            sex: Sex::Male,
            birth_year: Some(1980),
            height_cm: Some(height),
            bike_kg: 14.0,
            fields_changed_ms: fields_ms,
            weights: weights
                .iter()
                .map(|&(from_ms, kg, changed_ms)| WeightEntry {
                    from_ms,
                    kg,
                    changed_ms,
                })
                .collect(),
        }
    }

    #[test]
    fn merge_is_commutative_and_idempotent() {
        let a = state(5, 170.0, &[(1, 60.0, 1), (2, 61.0, 9)]);
        let b = state(7, 171.0, &[(2, 62.0, 4), (3, 63.0, 3)]);
        let ab = a.merged(&b);
        assert_eq!(ab, b.merged(&a));
        assert_eq!(ab.merged(&ab), ab);
        assert_eq!(a.merged(&a), a);
        assert_eq!(ab.height_cm, Some(171.0));
        assert_eq!(ab.fields_changed_ms, 7);
        assert_eq!(ab.weight_at(Some(2)), Some(61.0));
        // equal times: still symmetric
        let c = state(7, 172.0, &[(2, 65.0, 9)]);
        assert_eq!(b.merged(&c), c.merged(&b));
        assert_eq!(a.merged(&c), c.merged(&a));
    }

    #[test]
    fn merge_keeps_both_weight_histories() {
        let a = state(0, 170.0, &[(1, 60.0, 1)]);
        let b = state(0, 170.0, &[(2, 61.0, 2)]);
        let m = a.merged(&b);
        let from: Vec<i64> = m.weights.iter().map(|w| w.from_ms).collect();
        assert_eq!(from, [1, 2]);
    }

    #[test]
    fn debug_shows_no_values() {
        let mut p = BodyProfile::new();
        p.apply(&fields(Some(64.0)), 0, 7, 2026).unwrap();
        for text in [
            format!("{p:?}"),
            format!("{:?}", p.fields()),
            format!("{:?}", p.weights[0]),
        ] {
            for secret in ["64", "168", "1985"] {
                assert!(!text.contains(secret), "{text}");
            }
        }
        for sex in [Sex::Female, Sex::Male, Sex::Unspecified] {
            let text = format!("{sex:?}");
            for secret in ["Female", "Male", "Unspecified", "female", "male"] {
                assert!(!text.contains(secret), "{text}");
            }
        }
    }

    #[test]
    fn serde_is_snake_case_and_lenient() {
        let p: BodyProfile =
            serde_json::from_str(r#"{"sex":"unspecified","birth_year":null,"height_cm":null}"#)
                .unwrap();
        assert_eq!(p, BodyProfile::new());
        assert_eq!(serde_json::to_string(&Sex::Female).unwrap(), "\"female\"");
    }
}
