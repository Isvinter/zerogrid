//! Which photos of a day get into the book.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::picture::Measured;
use crate::source::Photo;

/// Photos much the same and this close in time are one burst.
const BURST_MS: i64 = 120_000;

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

/// What a model will say about a photo in step 2; without it `None`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Judgement {
    /// From 1 to 10.
    pub mark: u8,
    pub caption: String,
}

#[derive(Debug, Clone)]
pub struct Rated {
    pub photo: Photo,
    pub measured: Measured,
    pub judgement: Option<Judgement>,
    /// The higher, the better; from 0 to 1.
    pub score: f32,
}

/// The photos of a day, parted into those of the book and the rest; both in
/// the order of time, then file, and last what has no time.
#[derive(Debug, Clone, Default)]
pub struct Picked {
    pub chosen: Vec<Rated>,
    pub spare: Vec<Rated>,
}

/// Chooses among the photos of one day. Of photos that are nearly the same
/// only the sharpest can be chosen. The rest is spread over the time from the
/// first to the last photo; what has no time only gets the places left over.
pub fn pick(mut photos: Vec<(Photo, Measured, Option<Judgement>)>, amount: Amount) -> Picked {
    // By time, what has none last, then by file. Every tie below is settled by
    // this order, so the order the photos come in does not matter.
    photos.sort_by(|(a, ..), (b, ..)| {
        (a.taken.is_none(), a.taken, &a.file).cmp(&(b.taken.is_none(), b.taken, &b.file))
    });
    let standing = representatives(&photos);
    let sharpnesses: Vec<f32> = standing.iter().map(|&i| sharpness(&photos[i].1)).collect();
    let rated: Vec<Rated> = photos
        .into_iter()
        .map(|(photo, measured, judgement)| Rated {
            score: score(&measured, judgement.as_ref(), &sharpnesses),
            photo,
            measured,
            judgement,
        })
        .collect();

    let places = amount.per_day();
    let (timed, untimed): (Vec<usize>, Vec<usize>) = standing
        .into_iter()
        .partition(|&i| rated[i].photo.taken.is_some());
    let times: Vec<(i64, f32)> = timed
        .iter()
        .filter_map(|&i| Some((rated[i].photo.taken?.0, rated[i].score)))
        .collect();
    let mut chosen = vec![false; rated.len()];
    let by_time = spread(&times, places);
    let left = places - by_time.len();
    for k in by_time {
        chosen[timed[k]] = true;
    }
    // Without a time, the place in the order of the files stands for it.
    let order: Vec<(i64, f32)> = untimed
        .iter()
        .zip(0..)
        .map(|(&i, position)| (position, rated[i].score))
        .collect();
    for k in spread(&order, left) {
        chosen[untimed[k]] = true;
    }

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

/// The photo for the title: the best chosen one that is not upright, else the
/// best chosen one.
pub fn cover(days: &[Picked]) -> Option<Uuid> {
    days.iter()
        .flat_map(|day| &day.chosen)
        .min_by(|a, b| {
            let key = |r: &Rated| (r.photo.taken.is_none(), r.photo.taken);
            a.measured
                .portrait()
                .cmp(&b.measured.portrait())
                .then_with(|| b.score.total_cmp(&a.score))
                .then_with(|| key(a).cmp(&key(b)))
                .then_with(|| a.photo.file.cmp(&b.photo.file))
        })
        .map(|r| r.photo.id)
}

/// The photos that stand for their groups, as places in `photos`, which are in
/// the order of time. A group is a chain of photos much the same, each taken
/// at most `BURST_MS` after the one before; its sharpest stands for it.
fn representatives(photos: &[(Photo, Measured, Option<Judgement>)]) -> Vec<usize> {
    let follows = |last: usize, next: usize| {
        let ((a, seen, _), (b, now, _)) = (&photos[last], &photos[next]);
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
    let mark = |i: usize| photos[i].2.as_ref().map(|j| j.mark);
    let mut standing: Vec<usize> = groups
        .into_iter()
        .filter_map(|group| {
            group.into_iter().min_by(|&a, &b| {
                sharpness(&photos[b].1)
                    .total_cmp(&sharpness(&photos[a].1))
                    .then_with(|| mark(b).cmp(&mark(a)))
                    .then_with(|| a.cmp(&b))
            })
        })
        .collect();
    standing.sort_unstable();
    standing
}

/// The sharpness, with no number as the least of all.
fn sharpness(measured: &Measured) -> f32 {
    if measured.sharpness.is_nan() {
        f32::NEG_INFINITY
    } else {
        measured.sharpness
    }
}

/// The mark of the model; without one, mostly how sharp the photo is among
/// the `others` of its day, and its exposure.
fn score(measured: &Measured, judgement: Option<&Judgement>, others: &[f32]) -> f32 {
    if let Some(judgement) = judgement {
        return f32::from(judgement.mark.clamp(1, 10)) / 10.0;
    }
    let less = others.iter().filter(|&&s| s < sharpness(measured)).count();
    let rank = match others.len() {
        0 | 1 => 1.0,
        n => (less as f32 / (n - 1) as f32).min(1.0),
    };
    // `max` also turns no number into 0.
    0.7 * rank + 0.3 * measured.exposure.max(0.0)
}

/// Chooses `places` of the `(time, score)` pairs, which are in the order of
/// time, and returns where they are. The time from first to last is cut into
/// `places` equal parts and each gives its best; places still free go to what
/// is farthest in time from all chosen ones, then to the better.
fn spread(photos: &[(i64, f32)], places: usize) -> Vec<usize> {
    let (Some(&(first, _)), Some(&(last, _))) = (photos.first(), photos.last()) else {
        return Vec::new();
    };
    if places == 0 {
        return Vec::new();
    }
    let span = i128::from(last) - i128::from(first);
    let mut parts: Vec<Option<usize>> = vec![None; places];
    for (i, &(time, score)) in photos.iter().enumerate() {
        let after = i128::from(time) - i128::from(first);
        let part = (after * places as i128)
            .checked_div(span)
            .map_or(0, |part| (part as usize).min(places - 1));
        if parts[part].is_none_or(|best| score > photos[best].1) {
            parts[part] = Some(i);
        }
    }
    let mut chosen: Vec<usize> = parts.into_iter().flatten().collect();
    while chosen.len() < places.min(photos.len()) {
        let away = |i: usize| {
            chosen
                .iter()
                .map(|&c| photos[i].0.abs_diff(photos[c].0))
                .min()
        };
        let next = (0..photos.len())
            .filter(|i| !chosen.contains(i))
            .min_by(|&a, &b| {
                away(b)
                    .cmp(&away(a))
                    .then_with(|| photos[b].1.total_cmp(&photos[a].1))
                    .then_with(|| a.cmp(&b))
            });
        let Some(next) = next else { break };
        chosen.push(next);
    }
    chosen
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::when::LocalTime;

    const SECOND: i64 = 1000;
    const HOUR: i64 = 3600 * SECOND;

    type Input = (Photo, Measured, Option<Judgement>);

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

    fn marked(mut input: Input, mark: u8) -> Input {
        input.2 = Some(Judgement {
            mark,
            caption: String::new(),
        });
        input
    }

    fn ids(photos: &[Rated]) -> Vec<u128> {
        photos.iter().map(|r| r.photo.id.as_u128()).collect()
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
    fn in_a_burst_the_mark_settles_equal_sharpness_only() {
        let burst = vec![
            marked(shot(1, Some(0), 2.0), 3),
            marked(same_view(shot(2, Some(SECOND), 2.0), 1), 8),
            marked(same_view(shot(3, Some(2 * SECOND), 1.0), 1), 10),
        ];
        assert_eq!(ids(&pick(burst, Amount::Normal).chosen), [2]);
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
    fn the_score_is_the_rank_of_sharpness_and_the_exposure_or_the_mark() {
        let mut dark = shot(2, Some(HOUR), 50.0);
        dark.1.exposure = 0.5;
        let photos = vec![
            shot(1, Some(0), 1.0),
            dark,
            shot(3, Some(2 * HOUR), 900.0),
            marked(shot(4, Some(3 * HOUR), 0.0), 7),
        ];
        let p = pick(photos, Amount::Normal);
        let scores: Vec<f32> = p.chosen.iter().map(|r| r.score).collect();
        let third = 1.0 / 3.0;
        let expected = [0.7 * third + 0.3, 0.7 * 2.0 * third + 0.15, 1.0, 0.7];
        for (score, expected) in scores.iter().zip(expected) {
            assert!((score - expected).abs() < 1e-6, "{scores:?}");
        }
        assert_eq!(scores.len(), 4);
        // A single photo has the highest rank.
        let one = pick(vec![shot(1, Some(0), 0.0)], Amount::Normal);
        assert!((one.chosen[0].score - 1.0).abs() < 1e-6);
    }

    #[test]
    fn a_mark_out_of_range_counts_as_the_nearest_one() {
        for (mark, score) in [(0, 0.1), (1, 0.1), (10, 1.0), (255, 1.0)] {
            let picked = pick(vec![marked(shot(1, Some(0), 1.0), mark)], Amount::Normal);
            assert_eq!(picked.chosen[0].score, score, "{mark}");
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
        let mut photos: Vec<Input> = (1..5).map(|i| marked(shot(i, Some(0), 100.0), 5)).collect();
        photos.push(marked(shot(7, Some(0), 1.0), 9));
        let p = pick(photos, Amount::Short);
        // The blurred one with the good mark is in, one sharp one is not.
        assert_eq!(ids(&p.chosen), [1, 2, 3, 7]);
    }

    #[test]
    fn the_cover_is_the_best_landscape() {
        let first = pick(
            vec![
                marked(upright(shot(1, Some(0), 1.0)), 10),
                marked(shot(2, Some(HOUR), 1.0), 6),
            ],
            Amount::Normal,
        );
        let second = pick(
            vec![marked(shot(3, Some(24 * HOUR), 1.0), 8)],
            Amount::Normal,
        );
        assert_eq!(cover(&[first, second]), Some(Uuid::from_u128(3)));
    }

    #[test]
    fn without_landscape_the_cover_is_the_best_portrait() {
        let day = pick(
            vec![
                marked(upright(shot(1, Some(0), 1.0)), 4),
                marked(upright(shot(2, Some(HOUR), 1.0)), 9),
                marked(upright(shot(3, Some(2 * HOUR), 1.0)), 9),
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
}
