//! Which photos of a day get into the book.

use std::cmp::Ordering;
use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::model::{JUDGE_VERSION, Kind};
use crate::picture::Measured;
use crate::source::Photo;

/// Photos much the same and this close in time are one burst.
const BURST_MS: i64 = 120_000;
/// What each photo of a kind chosen for a day takes off the score of the
/// others of that kind, and how much that is at most.
const SAME_KIND: f32 = 0.15;
const SAME_KIND_MOST: f32 = 0.45;
/// What people add to the rank: a tour is remembered by them, while models
/// like views best.
const PEOPLE: f32 = 0.4;
/// From this rank on a photo gets in for a kind the day would lack, if another
/// kind has this many.
const RARE_RANK: f32 = 0.2;
const FREQUENT: usize = 3;
/// All kinds a book has; of equally frequent ones the first counts.
const KINDS: [Kind; 5] = [
    Kind::Landscape,
    Kind::People,
    Kind::Lodging,
    Kind::Detail,
    Kind::Other,
];

/// How many photos of a day a book takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Amount {
    Short,
    Normal,
    Many,
}

impl Amount {
    /// The most photos of one day.
    pub fn per_day(self) -> usize {
        match self {
            Amount::Short => 4,
            Amount::Normal => 8,
            Amount::Many => 15,
        }
    }
}

/// What a model says about a photo.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Judgement {
    /// The expected mark, from 1 to 9.
    pub mark: f32,
    pub kind: Kind,
    /// The [`JUDGE_VERSION`] it was asked with; before there was one, none was stored.
    #[serde(default)]
    pub version: u32,
}

impl Judgement {
    /// By the question of today.
    pub fn new(mark: f32, kind: Kind) -> Judgement {
        Judgement {
            mark,
            kind,
            version: JUDGE_VERSION,
        }
    }

    /// Whether it answers the question of today. An older one had no unsuitable photos.
    pub fn is_current(&self) -> bool {
        self.version >= JUDGE_VERSION
    }
}

/// The kind of a photo and the rank of its mark, from 0 to 1.
pub type Ranked = (Kind, f32);

#[derive(Debug, Clone)]
pub struct Rated {
    pub photo: Photo,
    pub measured: Measured,
    /// The higher, the better; from 0 to 1, and with people up to `PEOPLE` more.
    pub score: f32,
    /// Whether the score is the rank of a mark. Only such scores can be
    /// compared from day to day.
    pub marked: bool,
}

/// The photos of a day, parted into those of the book and the rest; both in
/// the order of time, then file, and last what has no time.
#[derive(Debug, Clone, Default)]
pub struct Picked {
    pub chosen: Vec<Rated>,
    pub spare: Vec<Rated>,
}

/// Those that stand for their bursts; only they are worth judging.
pub fn standing(photos: &[(Photo, Measured)]) -> Vec<Uuid> {
    let mut photos: Vec<(&Photo, &Measured)> = photos.iter().map(|(p, m)| (p, m)).collect();
    photos.sort_by(|(a, _), (b, _)| in_order(a, b));
    let standing = representatives(&photos).into_iter();
    standing.map(|i| photos[i].0.id).collect()
}

/// The place of each mark among all of the book, from 0 to 1; equal marks
/// share theirs. An unsuitable photo has none. A single mark stands in the middle, and one
/// that is no number has no place.
pub fn ranks(marks: &HashMap<Uuid, Judgement>) -> HashMap<Uuid, f32> {
    let marks = || {
        let marks = marks
            .iter()
            .filter(|(_, judged)| judged.kind != Kind::Unsuitable);
        let marks = marks.map(|(&id, judgement)| (id, judgement.mark));
        marks.filter(|(_, mark)| !mark.is_nan())
    };
    let mut sorted: Vec<f32> = marks().map(|(_, mark)| mark).collect();
    sorted.sort_by(f32::total_cmp);
    let rank = |mark: f32| {
        // The first and the last place of those equal to it.
        let first = sorted.partition_point(|&m| m < mark);
        let last = sorted.partition_point(|&m| m <= mark).saturating_sub(1);
        match sorted.len() {
            0 | 1 => 0.5,
            n => (first + last) as f32 / (2 * (n - 1)) as f32,
        }
    };
    marks().map(|(id, mark)| (id, rank(mark))).collect()
}

/// Chooses among the photos of one day, each ranked if a model judged it. Of
/// photos that are nearly the same only the sharpest can be chosen. The rest
/// is spread over the time from the first to the last photo; what has no time
/// only gets the places left over. Last, kinds that are missing get a place.
/// What is unsuitable is not even among the rest.
pub fn pick(mut photos: Vec<(Photo, Measured, Option<Ranked>)>, amount: Amount) -> Picked {
    photos.sort_by(|(a, ..), (b, ..)| in_order(a, b));
    leave_out_unsuitable(&mut photos);
    let seen: Vec<(&Photo, &Measured)> = photos.iter().map(|(p, m, _)| (p, m)).collect();
    let standing = representatives(&seen);
    let sharpnesses: Vec<f32> = standing.iter().map(|&i| sharpness(&photos[i].1)).collect();
    let marked = standing.iter().filter(|&&i| photos[i].2.is_some()).count();
    // With most marks missing they say too little about the day.
    let by_mark = marked > 0 && 2 * marked >= standing.len();
    let kinds: Vec<Option<Kind>> = photos
        .iter()
        .map(|(.., judged)| judged.filter(|_| by_mark).map(|(kind, _)| kind))
        .collect();
    // Without a mark a photo is most likely what most others are.
    let usual = most_frequent(standing.iter().filter_map(|&i| kinds[i])).map(|(kind, _)| kind);
    let rated: Vec<Rated> = photos
        .into_iter()
        .zip(&kinds)
        .map(|((photo, measured, judged), kind)| {
            let rank = judged.map(|(_, rank)| rank).filter(|rank| !rank.is_nan());
            let people = kind.or(usual) == Some(Kind::People);
            Rated {
                score: if by_mark {
                    let more = if people { PEOPLE } else { 0.0 };
                    rank.map_or(0.5, |rank| rank.clamp(0.0, 1.0)) + more
                } else {
                    score(&measured, &sharpnesses)
                },
                marked: by_mark && rank.is_some(),
                photo,
                measured,
            }
        })
        .collect();

    let places = amount.per_day();
    let (timed, untimed): (Vec<usize>, Vec<usize>) = standing
        .iter()
        .copied()
        .partition(|&i| rated[i].photo.taken.is_some());
    let candidate = |time: i64, i: usize| Candidate {
        time,
        score: rated[i].score,
        kind: kinds[i].or(usual),
    };
    let times: Vec<Candidate> = timed
        .iter()
        .filter_map(|&i| Some(candidate(rated[i].photo.taken?.0, i)))
        .collect();
    let mut chosen = vec![false; rated.len()];
    let mut had = Vec::new();
    let by_time = spread(&times, places, &mut had);
    let left = places - by_time.len();
    for k in by_time {
        chosen[timed[k]] = true;
    }
    // Without a time, the place in the order of the files stands for it.
    let order: Vec<Candidate> = untimed
        .iter()
        .zip(0..)
        .map(|(&i, position)| candidate(position, i))
        .collect();
    for k in spread(&order, left, &mut had) {
        chosen[untimed[k]] = true;
    }
    add_rare_kinds(&standing, &rated, &kinds, &mut chosen);

    let mut picked = Picked::default();
    for (photo, chosen) in rated.into_iter().zip(chosen) {
        if chosen {
            picked.chosen.push(photo);
        } else {
            picked.spare.push(photo);
        }
    }
    picked
}

/// If the photo that stands for a burst is unsuitable, the others are as well: they are much
/// the same, and nobody judged them.
fn leave_out_unsuitable(photos: &mut Vec<(Photo, Measured, Option<Ranked>)>) {
    let is_unfit = |i: usize| matches!(photos[i].2, Some((Kind::Unsuitable, _)));
    let seen: Vec<(&Photo, &Measured)> = photos.iter().map(|(p, m, _)| (p, m)).collect();
    let mut stay: Vec<bool> = (0..photos.len()).map(|i| !is_unfit(i)).collect();
    for burst in bursts(&seen) {
        if sharpest(&seen, &burst).is_some_and(is_unfit) {
            burst.into_iter().for_each(|i| stay[i] = false);
        }
    }
    let mut stay = stay.into_iter();
    photos.retain(|_| stay.next().unwrap_or(true));
}

/// The photo for the title: the best chosen one that is not upright, else the
/// best chosen one. One with a mark comes before one without.
pub fn cover(days: &[Picked]) -> Option<Uuid> {
    days.iter()
        .flat_map(|day| &day.chosen)
        .min_by(|a, b| {
            let key = |r: &Rated| (r.photo.taken.is_none(), r.photo.taken);
            a.measured
                .portrait()
                .cmp(&b.measured.portrait())
                .then_with(|| b.marked.cmp(&a.marked))
                .then_with(|| b.score.total_cmp(&a.score))
                .then_with(|| key(a).cmp(&key(b)))
                .then_with(|| a.photo.file.cmp(&b.photo.file))
        })
        .map(|r| r.photo.id)
}

/// By time, what has none last, then by file. Every tie is settled by this
/// order, so the order the photos come in does not matter.
fn in_order(a: &Photo, b: &Photo) -> Ordering {
    (a.taken.is_none(), a.taken, &a.file).cmp(&(b.taken.is_none(), b.taken, &b.file))
}

/// The photos that stand for their bursts, as places in `photos`, which are in
/// the order of time.
fn representatives(photos: &[(&Photo, &Measured)]) -> Vec<usize> {
    let bursts = bursts(photos).into_iter();
    let mut standing: Vec<usize> = bursts
        .filter_map(|burst| sharpest(photos, &burst))
        .collect();
    standing.sort_unstable();
    standing
}

/// The sharpest of a burst stands for it, of equally sharp ones the first.
fn sharpest(photos: &[(&Photo, &Measured)], burst: &[usize]) -> Option<usize> {
    burst.iter().copied().min_by(|&a, &b| {
        sharpness(photos[b].1)
            .total_cmp(&sharpness(photos[a].1))
            .then_with(|| a.cmp(&b))
    })
}

/// Chains of photos much the same, each taken at most `BURST_MS` after the one
/// before.
fn bursts(photos: &[(&Photo, &Measured)]) -> Vec<Vec<usize>> {
    let follows = |last: usize, next: usize| {
        let ((a, seen), (b, now)) = (photos[last], photos[next]);
        let near = a
            .taken
            .zip(b.taken)
            .is_some_and(|(a, b)| b.0.saturating_sub(a.0) <= BURST_MS);
        near && seen.alike(now)
    };
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for next in 0..photos.len() {
        let group = groups
            .iter_mut()
            .rev()
            .find(|g| g.last().is_some_and(|&last| follows(last, next)));
        match group {
            Some(group) => group.push(next),
            None => groups.push(vec![next]),
        }
    }
    groups
}

/// The sharpness, with no number as the least of all.
pub(crate) fn sharpness(measured: &Measured) -> f32 {
    if measured.sharpness.is_nan() {
        f32::NEG_INFINITY
    } else {
        measured.sharpness
    }
}

/// Without a model: mostly how sharp the photo is among the `others` of its
/// day, and its exposure.
pub(crate) fn score(measured: &Measured, others: &[f32]) -> f32 {
    let less = others.iter().filter(|&&s| s < sharpness(measured)).count();
    let rank = match others.len() {
        0 | 1 => 1.0,
        n => (less as f32 / (n - 1) as f32).min(1.0),
    };
    // `max` also turns no number into 0.
    0.7 * rank + 0.3 * measured.exposure.max(0.0)
}

/// The kind there is most of, and how many.
fn most_frequent(kinds: impl Iterator<Item = Kind>) -> Option<(Kind, usize)> {
    let mut counts = KINDS.map(|kind| (kind, 0));
    for kind in kinds {
        for (_, count) in counts.iter_mut().filter(|(k, _)| *k == kind) {
            *count += 1;
        }
    }
    // Of equal ones the last is found, so from behind.
    let most = counts.into_iter().rev().max_by_key(|&(_, count)| count);
    most.filter(|&(_, count)| count > 0)
}

/// Gives each kind that is among the `standing` photos but not among the
/// `chosen` ones the place of the weakest photo of the most frequent kind, as
/// long as that has enough; the best first. `Other` is no kind to miss. No
/// place is free here: as long as there is one, all photos are chosen.
fn add_rare_kinds(
    standing: &[usize],
    rated: &[Rated],
    kinds: &[Option<Kind>],
    chosen: &mut [bool],
) {
    let better = |a: &usize, b: &usize| {
        let by_score = rated[*b].score.total_cmp(&rated[*a].score);
        by_score.then(a.cmp(b))
    };
    let of = |kind: Kind| {
        let photos = standing.iter().copied();
        photos.filter(move |&i| kinds[i] == Some(kind))
    };
    let mut missing: Vec<usize> = KINDS
        .into_iter()
        .filter(|&kind| kind != Kind::Other && !of(kind).any(|i| chosen[i]))
        .filter_map(|kind| of(kind).min_by(better))
        .filter(|&i| rated[i].score >= RARE_RANK)
        .collect();
    missing.sort_by(better);
    for rare in missing {
        let taken = standing.iter().filter(|&&i| chosen[i]);
        let most = most_frequent(taken.filter_map(|&i| kinds[i]));
        let Some((most, _)) = most.filter(|&(_, count)| count >= FREQUENT) else {
            break;
        };
        if let Some(weakest) = of(most).filter(|&i| chosen[i]).max_by(better) {
            chosen[weakest] = false;
            chosen[rare] = true;
        }
    }
}

/// A photo that can be chosen.
struct Candidate {
    time: i64,
    score: f32,
    /// What it counts as.
    kind: Option<Kind>,
}

impl Candidate {
    /// The score, less for each photo of this kind among those the day `had`.
    fn worth(&self, had: &[Kind]) -> f32 {
        let same = had.iter().filter(|&&kind| Some(kind) == self.kind).count();
        self.score - (same as f32 * SAME_KIND).min(SAME_KIND_MOST)
    }
}

/// Chooses `places` of the photos, which are in the order of time, and returns
/// where they are. The time from first to last is cut into `places` equal
/// parts and each in turn gives its best; places still free go to what is
/// farthest in time from all chosen ones, then to the better. `had` are the
/// kinds the day has already; those of the chosen ones are added.
fn spread(photos: &[Candidate], places: usize, had: &mut Vec<Kind>) -> Vec<usize> {
    let (Some(first), Some(last)) = (photos.first(), photos.last()) else {
        return Vec::new();
    };
    if places == 0 {
        return Vec::new();
    }
    let span = i128::from(last.time) - i128::from(first.time);
    let mut parts: Vec<Vec<usize>> = vec![Vec::new(); places];
    for (i, photo) in photos.iter().enumerate() {
        let after = i128::from(photo.time) - i128::from(first.time);
        let part = (after * places as i128)
            .checked_div(span)
            .map_or(0, |part| (part as usize).min(places - 1));
        parts[part].push(i);
    }
    let better = |a: usize, b: usize, had: &[Kind]| {
        let worth = |i: usize| photos[i].worth(had);
        worth(b).total_cmp(&worth(a)).then(a.cmp(&b))
    };
    let mut chosen: Vec<usize> = Vec::new();
    for part in parts {
        if let Some(best) = part.into_iter().min_by(|&a, &b| better(a, b, had)) {
            chosen.push(best);
            had.extend(photos[best].kind);
        }
    }
    while chosen.len() < places.min(photos.len()) {
        let away = |i: usize| {
            chosen
                .iter()
                .map(|&c| photos[i].time.abs_diff(photos[c].time))
                .min()
        };
        let next = (0..photos.len())
            .filter(|i| !chosen.contains(i))
            .min_by(|&a, &b| away(b).cmp(&away(a)).then_with(|| better(a, b, had)));
        let Some(next) = next else { break };
        chosen.push(next);
        had.extend(photos[next].kind);
    }
    chosen
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::when::LocalTime;

    const SECOND: i64 = 1000;
    const HOUR: i64 = 3600 * SECOND;

    type Input = (Photo, Measured, Option<Ranked>);

    /// The print of a view below 256; any two views differ in 16 places or
    /// more, so they are not alike.
    fn print_of(view: u64) -> u64 {
        // Hadamard code words: any two differ in eight of 16 bits.
        let word = |digit: u64| {
            (0..16u64)
                .filter(|bit| (bit & digit).count_ones() % 2 == 1)
                .fold(0, |w, bit| w | 1 << bit)
        };
        let (low, high) = (word(view & 0xf), word(view >> 4));
        low | low << 16 | high << 32 | high << 48
    }

    /// A landscape photo of its own view; its id is `id`.
    fn shot(id: u64, taken: Option<i64>, sharpness: f32) -> Input {
        (
            Photo {
                id: Uuid::from_u128(id.into()),
                file: format!("{id:04}.jpg").into(),
                tour: None,
                taken: taken.map(LocalTime),
                place: None,
            },
            Measured {
                width: 4000,
                height: 3000,
                sharpness,
                exposure: 1.0,
                print: print_of(id),
                middle: 0.5,
            },
            None,
        )
    }

    fn same_view(mut input: Input, as_id: u64) -> Input {
        input.1.print = print_of(as_id);
        input
    }

    fn upright(mut input: Input) -> Input {
        (input.1.width, input.1.height) = (3000, 4000);
        input
    }

    fn of_kind(mut input: Input, kind: Kind, rank: f32) -> Input {
        input.2 = Some((kind, rank));
        input
    }

    fn marked(input: Input, rank: f32) -> Input {
        of_kind(input, Kind::Landscape, rank)
    }

    fn unmarked(photos: &[Input]) -> Vec<(Photo, Measured)> {
        photos.iter().map(|(p, m, _)| (p.clone(), *m)).collect()
    }

    fn ids(photos: &[Rated]) -> Vec<u128> {
        photos.iter().map(|r| r.photo.id.as_u128()).collect()
    }

    fn score_of(picked: &Picked, id: u128) -> f32 {
        let mut all = picked.chosen.iter().chain(&picked.spare);
        all.find(|r| r.photo.id.as_u128() == id).unwrap().score
    }

    /// Forty photos, a quarter of an hour apart, listed out of order.
    fn forty() -> Vec<Input> {
        (0..40)
            .map(|i| (i * 17) % 40)
            .map(|i| shot(i, Some(i as i64 * HOUR / 4), (i % 7) as f32))
            .collect()
    }

    #[test]
    fn of_a_burst_the_sharpest_stays() {
        let burst = vec![
            shot(1, Some(0), 1.0),
            same_view(shot(2, Some(SECOND), 3.0), 1),
            same_view(shot(3, Some(2 * SECOND), 2.0), 1),
        ];
        let p = pick(burst, Amount::Normal);
        assert_eq!(ids(&p.chosen), [2]);
        assert_eq!(ids(&p.spare), [1, 3]);
    }

    #[test]
    fn a_burst_is_a_chain_of_steps_of_two_minutes_at_most() {
        let chain = vec![
            shot(1, Some(0), 3.0),
            same_view(shot(2, Some(120 * SECOND), 1.0), 1),
            // Another view in between does not break the chain.
            shot(3, Some(130 * SECOND), 1.0),
            same_view(shot(4, Some(240 * SECOND), 2.0), 1),
            same_view(shot(5, Some(360 * SECOND + 1), 2.0), 1),
        ];
        let p = pick(chain, Amount::Normal);
        assert_eq!(ids(&p.chosen), [1, 3, 5]);
        assert_eq!(ids(&p.spare), [2, 4]);
    }

    #[test]
    fn of_a_burst_equally_sharp_the_first_stays_whatever_the_marks() {
        let burst = vec![
            marked(shot(1, Some(0), 2.0), 0.3),
            marked(same_view(shot(2, Some(SECOND), 2.0), 1), 0.8),
            marked(same_view(shot(3, Some(2 * SECOND), 1.0), 1), 1.0),
        ];
        assert_eq!(ids(&pick(burst, Amount::Normal).chosen), [1]);
    }

    #[test]
    fn only_the_sharpest_of_a_burst_is_judged() {
        let burst = [
            shot(1, Some(0), 1.0),
            same_view(shot(2, Some(SECOND), 3.0), 1),
            same_view(shot(3, Some(2 * SECOND), 2.0), 1),
        ];
        assert_eq!(standing(&unmarked(&burst)), [Uuid::from_u128(2)]);
    }

    #[test]
    fn those_that_are_judged_are_those_that_can_be_chosen() {
        // Out of order, equally sharp, and one without a time.
        let photos = vec![
            shot(5, None, 1.0),
            same_view(shot(3, Some(2 * SECOND), 2.0), 1),
            shot(4, Some(HOUR), 1.0),
            same_view(shot(2, Some(SECOND), 2.0), 1),
            shot(1, Some(0), 1.0),
        ];
        let standing: Vec<u128> = standing(&unmarked(&photos))
            .iter()
            .map(Uuid::as_u128)
            .collect();
        assert_eq!(standing, [2, 4, 5]);
        assert_eq!(standing, ids(&pick(photos, Amount::Normal).chosen));
    }

    fn ranks_of(marks: &[f32]) -> Vec<Option<f32>> {
        let id = |i: usize| Uuid::from_u128(i as u128);
        let kind = Kind::Other;
        let judged = marks.iter().enumerate();
        let judged = judged.map(|(i, &mark)| (id(i), Judgement::new(mark, kind)));
        let ranks = ranks(&judged.collect());
        (0..marks.len())
            .map(|i| ranks.get(&id(i)).copied())
            .collect()
    }

    #[test]
    fn marks_become_places_in_the_book() {
        let r = ranks_of(&[6.9, 7.0, 7.0, 7.4]);
        assert_eq!(r, [0.0, 0.5, 0.5, 1.0].map(Some));
        // Nothing to compare with is neither good nor bad.
        assert_eq!(ranks_of(&[8.0]), [Some(0.5)]);
        assert_eq!(ranks_of(&[7.0; 3]), [Some(0.5); 3]);
        assert!(ranks_of(&[]).is_empty());
    }

    #[test]
    fn a_mark_that_is_no_number_has_no_place() {
        assert_eq!(
            ranks_of(&[f32::NAN, 5.0, 6.0]),
            [None, Some(0.0), Some(1.0)]
        );
    }

    const HUT: u64 = 100;

    /// Landscapes of these ranks, a quarter of an hour apart, and a hut in the
    /// middle of the day.
    fn landscapes_and_a_hut(ranks: &[f32], hut: f32) -> Vec<Input> {
        let quarter = HOUR / 4;
        let mut photos: Vec<Input> = (0..)
            .zip(ranks)
            .map(|(i, &rank)| marked(shot(i, Some(i as i64 * quarter), 1.0), rank))
            .collect();
        let middle = (ranks.len() as i64 - 1) * quarter / 2;
        photos.push(of_kind(shot(HUT, Some(middle), 1.0), Kind::Lodging, hut));
        photos
    }

    /// Thirty ranks from 0.5 to 1.
    fn thirty() -> Vec<f32> {
        (0..30).map(|i| 0.5 + 0.5 * i as f32 / 29.0).collect()
    }

    /// Numbers that look like chance and are the same every time.
    struct Dice(u64);

    impl Dice {
        fn below(&mut self, n: usize) -> usize {
            self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005) + 1;
            (self.0 >> 33) as usize % n
        }

        fn shuffled(&mut self, mut ranks: Vec<f32>) -> Vec<f32> {
            for i in (1..ranks.len()).rev() {
                ranks.swap(i, self.below(i + 1));
            }
            ranks
        }
    }

    #[test]
    fn a_hut_among_panoramas_gets_in() {
        let p = pick(landscapes_and_a_hut(&thirty(), 0.35), Amount::Normal);
        assert!(ids(&p.chosen).contains(&HUT.into()));
        // The kind steers the choice, not what the photo is worth.
        assert_eq!(score_of(&p, HUT.into()), 0.35);
        assert_eq!(score_of(&p, 29), 1.0);
    }

    #[test]
    fn a_bad_photo_does_not_get_in_for_its_kind() {
        let p = pick(landscapes_and_a_hut(&thirty(), 0.0), Amount::Normal);
        assert!(!ids(&p.chosen).contains(&HUT.into()));
    }

    #[test]
    fn a_hut_gets_in_however_the_ranks_lie_over_the_day() {
        let mut dice = Dice(1);
        for round in 0..200 {
            let ranks = dice.shuffled(thirty());
            for amount in [Amount::Short, Amount::Normal, Amount::Many] {
                for (hut, gets_in) in [(0.35, true), (0.2, true), (0.0, false)] {
                    let p = pick(landscapes_and_a_hut(&ranks, hut), amount);
                    let found = ids(&p.chosen).contains(&HUT.into());
                    assert_eq!(found, gets_in, "{round} {amount:?} {hut}");
                    assert_eq!(p.chosen.len(), amount.per_day(), "{round} {amount:?}");
                }
            }
        }
    }

    #[test]
    fn rare_kinds_never_change_how_many_are_chosen() {
        let mut dice = Dice(2);
        for round in 0..200 {
            let photos: Vec<Input> = (0..1 + dice.below(25) as u64)
                .map(|i| {
                    let time = (dice.below(6) > 0).then(|| dice.below(10) as i64 * HOUR);
                    let photo = shot(i, time, 1.0);
                    match dice.below(6) {
                        5 => photo,
                        kind => of_kind(photo, KINDS[kind], dice.below(11) as f32 / 10.0),
                    }
                })
                .collect();
            let n = photos.len();
            let p = pick(photos, Amount::Normal);
            assert_eq!(p.chosen.len(), n.min(8), "{round}");
            assert_eq!(p.chosen.len() + p.spare.len(), n, "{round}");
        }
    }

    #[test]
    fn a_short_day_loses_nothing_for_a_rare_kind() {
        let p = pick(landscapes_and_a_hut(&[0.9, 0.8], 0.3), Amount::Short);
        assert_eq!(ids(&p.chosen), [0, HUT.into(), 1]);
    }

    /// Three landscapes and a photo without a mark, one for each of four
    /// places, and right after the first a photo of a rare kind.
    fn full_day_and(kind: Kind, rank: f32) -> Vec<Input> {
        vec![
            marked(shot(1, Some(0), 1.0), 0.9),
            of_kind(shot(2, Some(SECOND), 1.0), kind, rank),
            shot(3, Some(HOUR), 1.0),
            marked(shot(4, Some(2 * HOUR), 1.0), 0.7),
            marked(shot(5, Some(3 * HOUR), 1.0), 0.8),
        ]
    }

    #[test]
    fn a_rare_kind_takes_the_place_of_the_weakest_of_the_most_frequent_kind() {
        let chosen = |kind, rank| ids(&pick(full_day_and(kind, rank), Amount::Short).chosen);
        // Not of the one without a mark, though that stands at 0.5.
        assert_eq!(chosen(Kind::Lodging, 0.2), [1, 2, 3, 5]);
        assert_eq!(chosen(Kind::Lodging, 0.19), [1, 3, 4, 5]);
        assert_eq!(chosen(Kind::Other, 0.6), [1, 3, 4, 5]);
    }

    #[test]
    fn the_best_of_the_missing_kinds_gets_in_first() {
        // The landscapes have room for two others only.
        let photos = vec![
            marked(shot(1, Some(0), 1.0), 1.0),
            of_kind(shot(2, Some(SECOND), 1.0), Kind::Lodging, PEOPLE),
            of_kind(shot(3, Some(2 * SECOND), 1.0), Kind::People, 0.0),
            of_kind(shot(4, Some(3 * SECOND), 1.0), Kind::Detail, 0.9),
            marked(shot(5, Some(HOUR), 1.0), 0.9),
            marked(shot(6, Some(2 * HOUR), 1.0), 0.8),
            marked(shot(7, Some(3 * HOUR), 1.0), 0.7),
        ];
        // Of the two equal ones the earlier.
        assert_eq!(ids(&pick(photos, Amount::Short).chosen), [1, 2, 4, 5]);
    }

    #[test]
    fn people_come_before_a_somewhat_better_view() {
        let day = |people| {
            let mut photos: Vec<Input> = (1..5)
                .map(|i| marked(shot(i, Some(i as i64 * HOUR), 1.0), 0.7))
                .collect();
            photos.extend((5..9).map(|i| {
                let taken = Some((i as i64 - 4) * HOUR + SECOND);
                of_kind(shot(i, taken, 1.0), Kind::People, people)
            }));
            let kinds = pick(photos, Amount::Short).chosen;
            kinds.iter().filter(|r| r.photo.id.as_u128() > 4).count()
        };
        // Views still belong in: each one chosen makes the next less likely.
        assert_eq!(day(0.7), 3);
        assert_eq!(day(0.5), 3);
        assert_eq!(day(0.0), 1);
    }

    #[test]
    fn of_equally_weak_ones_the_last_makes_room() {
        let mut photos = full_day_and(Kind::Detail, 0.3);
        photos[3] = marked(photos[3].clone(), 0.8);
        assert_eq!(ids(&pick(photos, Amount::Short).chosen), [1, 2, 3, 4]);
    }

    #[test]
    fn a_kind_with_two_photos_gives_none_away() {
        let mut photos = full_day_and(Kind::Lodging, 0.3);
        photos[2] = of_kind(photos[2].clone(), Kind::People, 0.5);
        photos[3] = of_kind(photos[3].clone(), Kind::People, 0.7);
        assert_eq!(ids(&pick(photos, Amount::Short).chosen), [1, 3, 4, 5]);
    }

    #[test]
    fn without_a_mark_a_photo_counts_as_the_most_frequent_kind() {
        let mut photos: Vec<Input> = (1..6).map(|i| marked(shot(i, Some(0), 1.0), 0.9)).collect();
        photos.push(shot(6, Some(0), 1.0));
        // The fourth landscape is worth 0.45, less than 0.5.
        let p = pick(photos, Amount::Short);
        assert_eq!(ids(&p.chosen), [1, 2, 3, 4]);
        assert_eq!(score_of(&p, 6), 0.5);
    }

    #[test]
    fn among_people_a_photo_without_a_mark_is_not_left_behind() {
        let mut photos: Vec<Input> = [0.9, 0.8, 0.7, 0.2, 0.1]
            .into_iter()
            .zip(1..)
            .map(|(rank, i)| of_kind(shot(i, Some(0), 1.0), Kind::People, rank))
            .collect();
        photos.push(shot(6, Some(0), 1.0));
        let p = pick(photos, Amount::Short);
        assert_eq!(ids(&p.chosen), [1, 2, 3, 6]);
    }

    #[test]
    fn people_come_first_on_the_cover_too() {
        let photos = vec![
            marked(shot(1, Some(0), 1.0), 0.8),
            of_kind(shot(2, Some(HOUR), 1.0), Kind::People, 0.6),
        ];
        let day = pick(photos, Amount::Normal);
        assert_eq!(cover(&[day]), Some(Uuid::from_u128(2)));
    }

    #[test]
    fn of_equally_frequent_kinds_it_counts_as_the_first() {
        let photos = vec![
            shot(0, Some(0), 1.0),
            of_kind(shot(1, Some(0), 1.0), Kind::People, 0.9),
            of_kind(shot(2, Some(0), 1.0), Kind::People, 0.9),
            marked(shot(3, Some(0), 1.0), 0.5),
            marked(shot(4, Some(0), 1.0), 0.5),
        ];
        // As one of the people it would be worth 0.2 in the end.
        assert_eq!(ids(&pick(photos, Amount::Short).chosen), [0, 1, 2, 3]);
    }

    #[test]
    fn a_kind_counts_less_at_free_places_too() {
        // All at one time: the first part gives one, three places are free.
        let mut photos: Vec<Input> = (1..7).map(|i| marked(shot(i, Some(0), 1.0), 0.9)).collect();
        photos.push(of_kind(shot(8, Some(0), 1.0), Kind::People, 0.8));
        let p = pick(photos, Amount::Short);
        assert_eq!(ids(&p.chosen), [1, 2, 3, 8]);
    }

    #[test]
    fn never_more_than_the_most_is_taken_off_for_a_kind() {
        let mut photos: Vec<Input> = (1..9).map(|i| marked(shot(i, Some(0), 1.0), 0.9)).collect();
        photos.push(of_kind(shot(9, Some(0), 1.0), Kind::Other, 0.44));
        let p = pick(photos, Amount::Normal);
        assert_eq!(ids(&p.chosen), [1, 2, 3, 4, 5, 6, 7, 8]);
    }

    #[test]
    fn a_kind_the_day_has_counts_for_photos_without_time_too() {
        let mut photos: Vec<Input> = (1..4)
            .map(|i| marked(shot(i, Some(i as i64 * HOUR), 1.0), 0.5))
            .collect();
        photos.push(marked(shot(4, None, 1.0), 0.8));
        photos.push(of_kind(shot(5, None, 1.0), Kind::Lodging, 0.5));
        let p = pick(photos, Amount::Short);
        assert_eq!(ids(&p.chosen), [1, 2, 3, 5]);
    }

    #[test]
    fn a_photo_without_a_mark_stands_in_the_middle() {
        let p = pick(
            vec![
                marked(shot(1, Some(0), 1.0), 0.2),
                marked(shot(2, Some(HOUR), 1.0), 0.9),
                shot(3, Some(2 * HOUR), 900.0),
            ],
            Amount::Normal,
        );
        assert_eq!(score_of(&p, 3), 0.5);
        assert_eq!(score_of(&p, 1), 0.2);
    }

    #[test]
    fn a_rank_that_is_no_number_counts_as_the_middle() {
        let photos = vec![
            marked(shot(1, Some(0), 1.0), f32::NAN),
            marked(shot(2, Some(HOUR), 1.0), 0.2),
        ];
        let p = pick(photos, Amount::Normal);
        assert_eq!(score_of(&p, 1), 0.5);
        // It is no mark, so the other one is the cover.
        assert_eq!(cover(&[p]), Some(Uuid::from_u128(2)));
    }

    #[test]
    fn a_day_mostly_without_marks_is_chosen_as_without_a_model() {
        let judged = |n: usize| {
            let mut photos = forty();
            for photo in photos.iter_mut().take(n) {
                *photo = marked(photo.clone(), 1.0);
            }
            pick(photos, Amount::Normal)
        };
        let scores = |p: &Picked| p.chosen.iter().map(|r| r.score).collect::<Vec<_>>();
        let (without, with) = (judged(0), judged(19));
        assert_eq!(ids(&with.chosen), ids(&without.chosen));
        assert_eq!(scores(&with), scores(&without));
        // With half of them judged the marks count.
        let half = judged(20);
        let all = half.chosen.iter().chain(&half.spare);
        assert_eq!(all.filter(|r| r.score == 0.5).count(), 20);
    }

    #[test]
    fn only_photos_that_can_be_chosen_say_whether_a_day_has_marks() {
        let mut photos = vec![marked(shot(1, Some(0), 9.0), 0.2)];
        photos.extend((2..5).map(|i| same_view(shot(i, Some(i as i64), 1.0), 1)));
        let p = pick(photos, Amount::Normal);
        assert_eq!(ids(&p.chosen), [1]);
        assert_eq!(score_of(&p, 1), 0.2);
    }

    #[test]
    fn the_same_view_an_hour_later_is_another_photo() {
        let p = pick(
            vec![
                shot(1, Some(0), 1.0),
                same_view(shot(2, Some(HOUR), 1.0), 1),
            ],
            Amount::Normal,
        );
        assert_eq!(p.chosen.len(), 2);
    }

    #[test]
    fn the_day_is_covered_evenly() {
        let mut photos: Vec<Input> = (0..20)
            .map(|i| shot(i, Some(8 * HOUR + i as i64 * SECOND), 10.0))
            .collect();
        photos.push(shot(100, Some(12 * HOUR), 1.0));
        photos.push(shot(200, Some(16 * HOUR), 1.0));
        let p = pick(photos, Amount::Short);
        assert!(ids(&p.chosen).contains(&100) && ids(&p.chosen).contains(&200));
        assert_eq!(p.chosen.len(), 4);
    }

    #[test]
    fn a_free_place_goes_far_from_the_chosen_ones() {
        // Four places over 8 hours; only the first and the last part hold
        // photos. The other two go to the middle of what is left.
        let photos = [0, 10, 3600, 7000, 8 * 3600]
            .iter()
            .enumerate()
            .map(|(i, &s)| shot(i as u64, Some(s * SECOND), if i == 0 { 9.0 } else { 1.0 }))
            .collect();
        let p = pick(photos, Amount::Short);
        // 7000 s is farthest from 0 and 8 h, then 3600 s, not 10 s.
        assert_eq!(ids(&p.chosen), [0, 2, 3, 4]);
    }

    #[test]
    fn few_photos_are_all_taken() {
        let photos = (0..3).map(|i| shot(i, Some(0), 1.0)).collect();
        let p = pick(photos, Amount::Normal);
        assert_eq!(p.chosen.len(), 3);
        assert!(p.spare.is_empty());
    }

    #[test]
    fn photos_of_one_instant_fill_the_places_by_score() {
        let photos = (0..6).map(|i| shot(i, Some(0), i as f32)).collect();
        let p = pick(photos, Amount::Short);
        assert_eq!(ids(&p.chosen), [2, 3, 4, 5]);
        assert_eq!(ids(&p.spare), [0, 1]);
    }

    #[test]
    fn an_empty_day_has_no_photos_and_no_cover() {
        let p = pick(Vec::new(), Amount::Many);
        assert!(p.chosen.is_empty() && p.spare.is_empty());
        assert_eq!(cover(&[p]), None);
        assert_eq!(cover(&[]), None);
    }

    #[test]
    fn without_marks_the_score_is_the_rank_of_sharpness_and_the_exposure() {
        let mut dark = shot(2, Some(HOUR), 50.0);
        dark.1.exposure = 0.5;
        let photos = vec![
            shot(1, Some(0), 1.0),
            dark,
            shot(3, Some(2 * HOUR), 900.0),
            shot(4, Some(3 * HOUR), 0.0),
        ];
        let p = pick(photos, Amount::Normal);
        let scores: Vec<f32> = p.chosen.iter().map(|r| r.score).collect();
        let third = 1.0 / 3.0;
        let expected = [0.7 * third + 0.3, 0.7 * 2.0 * third + 0.15, 1.0, 0.3];
        for (score, expected) in scores.iter().zip(expected) {
            assert!((score - expected).abs() < 1e-6, "{scores:?}");
        }
        assert_eq!(scores.len(), 4);
        // A single photo has the highest rank.
        let one = pick(vec![shot(1, Some(0), 0.0)], Amount::Normal);
        assert!((one.chosen[0].score - 1.0).abs() < 1e-6);
    }

    #[test]
    fn a_rank_out_of_range_counts_as_the_nearest_one() {
        for (rank, score) in [(-1.0, 0.0), (0.0, 0.0), (1.0, 1.0), (7.0, 1.0)] {
            let picked = pick(vec![marked(shot(1, Some(0), 1.0), rank)], Amount::Normal);
            assert_eq!(picked.chosen[0].score, score, "{rank}");
        }
    }

    #[test]
    fn a_sharpness_that_is_no_number_counts_as_the_worst() {
        let burst = vec![
            shot(1, Some(0), f32::NAN),
            same_view(shot(2, Some(SECOND), 0.0), 1),
            shot(3, Some(HOUR), 1.0),
        ];
        let p = pick(burst, Amount::Normal);
        assert_eq!(ids(&p.chosen), [2, 3]);
        assert!(p.chosen.iter().chain(&p.spare).all(|r| r.score.is_finite()));
    }

    #[test]
    fn the_amounts_are_kept() {
        assert_eq!(
            [4, 8, 15],
            [Amount::Short, Amount::Normal, Amount::Many].map(|a| pick(forty(), a).chosen.len())
        );
    }

    #[test]
    fn chosen_photos_are_in_order_of_time() {
        let p = pick(forty(), Amount::Many);
        assert!(p.chosen.is_sorted_by_key(|r| r.photo.taken));
        assert!(p.spare.is_sorted_by_key(|r| r.photo.taken));
        assert_eq!(p.chosen.len() + p.spare.len(), 40);
    }

    #[test]
    fn photos_without_time_are_kept_apart_and_last() {
        // The same view twice, without time: no burst.
        let photos = vec![
            shot(1, None, 1.0),
            same_view(shot(2, None, 1.0), 1),
            shot(3, Some(HOUR), 1.0),
        ];
        let p = pick(photos, Amount::Normal);
        assert_eq!(ids(&p.chosen), [3, 1, 2]);
        assert_eq!(p.chosen.last().unwrap().photo.taken, None);
    }

    #[test]
    fn photos_without_time_only_fill_what_is_left() {
        let mut photos: Vec<Input> = (0..4).map(|i| shot(i, Some(0), 0.0)).collect();
        photos.push(shot(9, None, 100.0));
        let p = pick(photos, Amount::Short);
        assert_eq!(ids(&p.chosen), [0, 1, 2, 3]);
        assert_eq!(ids(&p.spare), [9]);
    }

    #[test]
    fn without_any_time_the_choice_is_spread_over_the_file_names() {
        // The first eight are the sharpest.
        let photos = (0..16)
            .rev()
            .map(|i| {
                shot(
                    i,
                    None,
                    if i < 8 {
                        100.0 - i as f32
                    } else {
                        16.0 - i as f32
                    },
                )
            })
            .collect();
        let p = pick(photos, Amount::Short);
        assert_eq!(ids(&p.chosen), [0, 4, 8, 12]);
    }

    #[test]
    fn a_mark_counts_more_than_sharpness() {
        let mut photos: Vec<Input> = (1..5)
            .map(|i| marked(shot(i, Some(0), 100.0), 0.5))
            .collect();
        photos.push(marked(shot(7, Some(0), 1.0), 0.9));
        let p = pick(photos, Amount::Short);
        // The blurred one with the good mark is in, one sharp one is not.
        assert_eq!(ids(&p.chosen), [1, 2, 3, 7]);
    }

    #[test]
    fn the_cover_is_the_best_landscape() {
        let first = pick(
            vec![
                marked(upright(shot(1, Some(0), 1.0)), 1.0),
                marked(shot(2, Some(HOUR), 1.0), 0.6),
            ],
            Amount::Normal,
        );
        let second = pick(
            vec![marked(shot(3, Some(24 * HOUR), 1.0), 0.8)],
            Amount::Normal,
        );
        assert_eq!(cover(&[first, second]), Some(Uuid::from_u128(3)));
    }

    #[test]
    fn a_marked_landscape_is_the_cover_before_one_without_a_mark() {
        let next_day = Some(24 * HOUR);
        let judged = pick(
            vec![
                marked(shot(1, Some(0), 1.0), 0.9),
                marked(shot(2, Some(HOUR), 1.0), 0.1),
                shot(3, Some(2 * HOUR), 1.0),
            ],
            Amount::Normal,
        );
        let unjudged = pick(vec![shot(4, next_day, 900.0)], Amount::Normal);
        assert_eq!(unjudged.chosen[0].score, 1.0);
        let days = [unjudged.clone(), judged.clone()];
        assert_eq!(cover(&days), Some(Uuid::from_u128(1)));
        // A weak mark is still one; the 0.5 of the third photo is none.
        let mut weak = judged;
        weak.chosen.remove(0);
        assert_eq!(cover(&[unjudged.clone(), weak]), Some(Uuid::from_u128(2)));
        // But any landscape comes before an upright photo.
        let portrait = marked(upright(shot(5, Some(0), 1.0)), 1.0);
        let portrait = pick(vec![portrait], Amount::Normal);
        assert_eq!(cover(&[portrait, unjudged]), Some(Uuid::from_u128(4)));
    }

    #[test]
    fn a_mark_that_did_not_count_does_not_help_to_the_cover() {
        // One of three has a mark, so the day is taken as without a model.
        let day = pick(
            vec![
                marked(shot(1, Some(0), 1.0), 1.0),
                shot(2, Some(HOUR), 9.0),
                shot(3, Some(2 * HOUR), 5.0),
            ],
            Amount::Normal,
        );
        assert_eq!(cover(&[day]), Some(Uuid::from_u128(2)));
    }

    #[test]
    fn without_landscape_the_cover_is_the_best_portrait() {
        let day = pick(
            vec![
                marked(upright(shot(1, Some(0), 1.0)), 0.4),
                marked(upright(shot(2, Some(HOUR), 1.0)), 0.9),
                marked(upright(shot(3, Some(2 * HOUR), 1.0)), 0.9),
            ],
            Amount::Normal,
        );
        // Of two equally good ones the earlier.
        assert_eq!(cover(&[day]), Some(Uuid::from_u128(2)));
    }

    #[test]
    fn the_choice_is_the_same_every_time() {
        // Many ties: equal times, sharpness and exposure.
        let day = || -> Vec<Input> {
            (0..30)
                .map(|i| shot(i, (i % 5 != 0).then(|| (i / 6) as i64 * HOUR), 1.0))
                .collect()
        };
        let mut shuffled = day();
        shuffled.reverse();
        shuffled.rotate_left(11);
        let (a, b) = (pick(day(), Amount::Normal), pick(shuffled, Amount::Normal));
        assert_eq!(ids(&a.chosen), ids(&b.chosen));
        assert_eq!(ids(&a.spare), ids(&b.spare));
    }

    #[test]
    fn what_is_unsuitable_is_neither_chosen_nor_kept_to_change_for() {
        let unfit = |input| of_kind(input, Kind::Unsuitable, 1.0);
        let photos = vec![
            marked(shot(1, Some(0), 1.0), 0.1),
            unfit(shot(2, Some(HOUR), 1.0)),
            // Not judged, but much the same as the sharper one that was.
            same_view(shot(3, Some(2 * HOUR), 1.0), 7),
            unfit(same_view(shot(4, Some(2 * HOUR + SECOND), 2.0), 7)),
            marked(shot(5, Some(3 * HOUR), 1.0), 0.2),
            unfit(shot(6, None, 1.0)),
        ];
        for amount in [Amount::Short, Amount::Many] {
            let picked = pick(photos.clone(), amount);
            assert_eq!(ids(&picked.chosen), [1, 5]);
            assert!(picked.spare.is_empty());
        }
        let picked = pick(photos[1..2].to_vec(), Amount::Many);
        assert!(picked.chosen.is_empty() && picked.spare.is_empty());
    }

    #[test]
    fn an_unsuitable_photo_beside_a_better_one_goes_alone() {
        let photos = vec![
            marked(shot(1, Some(0), 2.0), 0.5),
            of_kind(
                same_view(shot(2, Some(SECOND), 1.0), 1),
                Kind::Unsuitable,
                1.0,
            ),
        ];
        let picked = pick(photos, Amount::Many);
        assert_eq!((ids(&picked.chosen), picked.spare.len()), (vec![1], 0));
    }
}
