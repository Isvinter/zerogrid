//! What holds for the pages of every review.

use super::*;

/// With fewer good photos left a side of a mixed book may have no more to give: none of
/// them may be of a day that can have another one.
const ENOUGH_LEFT: usize = 12;

/// Everything that holds for each review.
pub(super) fn check(sample: &Sample, plan: &PlannedPages) {
    assert_eq!(plan.chapters.len(), sample.outline.chapters.len());
    let standing = standing(plan);
    let once: HashSet<&Uuid> = standing.iter().collect();
    assert_eq!(once.len(), standing.len(), "twice");
    let known: HashMap<Uuid, &Known> = sample.known.iter().map(|k| (k.offer.id, k)).collect();
    let spare = plan.chapters.iter().flat_map(|c| &c.spare);
    assert!(
        standing
            .iter()
            .chain(spare)
            .all(|id| may_be_printed(known[id]))
    );
    for (at, (planned, chapter)) in plan
        .chapters
        .iter()
        .zip(&sample.outline.chapters)
        .enumerate()
    {
        let ticked = |day: &&OutlineDay| chapter.ticked && day.ticked;
        let days: Vec<&OutlineDay> = chapter.days.iter().filter(ticked).collect();
        let day_of = |id: &Uuid| days.iter().position(|day| day.photos.contains(id));
        let photos: Vec<Uuid> = planned
            .opener
            .into_iter()
            .chain(on_pages(planned))
            .collect();
        // Every day comes before one has a third.
        let mut counts = vec![0; days.len()];
        for photo in &photos {
            counts[day_of(photo).expect("of another chapter or day")] += 1;
        }
        let usable = |day: &&OutlineDay| {
            day.photos
                .iter()
                .any(|id| known.get(id).is_some_and(|k| may_be_printed(k)) && !once.contains(id))
        };
        let missing = days
            .iter()
            .zip(&counts)
            .any(|(day, n)| *n == 0 && usable(day));
        assert!(
            !missing || counts.iter().all(|n| *n <= 2),
            "chapter {at}: {counts:?}"
        );
        assert!(planned.spare.len() <= 12);
        for spare in &planned.spare {
            assert!(!once.contains(spare) && day_of(spare).is_some());
        }
        // In the order of time.
        let mut before = None;
        for page in &planned.pages {
            assert_eq!(page.photos.len(), page.cut.count());
            let times = page.photos.iter().map(|id| known[id].offer.taken);
            let (first, last) = (times.clone().min(), times.max());
            assert!(before <= first, "chapter {at}");
            before = last;
        }
    }
    check_days(sample, plan);
    if sample.order.kind == ReviewKind::Mixed {
        check_sides(sample, plan);
    }
}

/// Whether a photo may be printed at all, by what a model said of it.
pub(super) fn may_be_printed(known: &Known) -> bool {
    let mark = known
        .mark
        .is_none_or(|judged| judged.mark >= 3.0 && judged.kind != Kind::Unsuitable);
    mark && known.measured.width > 0
}

/// The photos that could stand somewhere, but do not.
fn left_over(sample: &Sample, plan: &PlannedPages) -> HashSet<Uuid> {
    let mut left: HashSet<Uuid> = sample.lists().into_iter().flatten().collect();
    let of_use = |known: &&Known| may_be_printed(known);
    let of_use: HashSet<Uuid> = sample
        .known
        .iter()
        .filter(of_use)
        .map(|known| known.offer.id)
        .collect();
    left.retain(|photo| of_use.contains(photo));
    for photo in standing(plan) {
        left.remove(&photo);
    }
    left
}

/// No day with a photo is missing while the book is shorter than wished for.
fn check_days(sample: &Sample, plan: &PlannedPages) {
    let whole = match sample.order.extent {
        Extent::Short => 20,
        Extent::Normal => 40,
        Extent::Long => 60,
    };
    let (length, left) = (length(sample, plan), left_over(sample, plan));
    for (planned, chapter) in plan.chapters.iter().zip(&sample.outline.chapters) {
        let on: HashSet<Uuid> = planned
            .opener
            .into_iter()
            .chain(on_pages(planned))
            .collect();
        for day in &chapter.days {
            let shown = day.photos.iter().any(|photo| on.contains(photo));
            let could = day.photos.iter().any(|photo| left.contains(photo));
            assert!(
                shown || !could || length >= whole,
                "a day in {length} pages"
            );
        }
    }
}

/// Neither side has more than two thirds of the pages or of the photos on them, if the
/// other has photos left.
fn check_sides(sample: &Sample, plan: &PlannedPages) {
    let days = sample.outline.chapters.iter().flat_map(|c| &c.days);
    let side = days.flat_map(|day| {
        let side = usize::from(matches!(day.what, Away | Home));
        day.photos.iter().map(move |photo| (*photo, side))
    });
    let side: HashMap<Uuid, usize> = side.collect();
    let left = left_over(sample, plan);
    let known = sample.known.iter();
    let good: HashSet<Uuid> = known
        .filter(|known| known.mark.is_none_or(|judged| judged.mark >= 4.0))
        .map(|known| known.offer.id)
        .collect();
    let pages: Vec<&PlannedPage> = plan.chapters.iter().flat_map(|c| &c.pages).collect();
    let of_side = |page: &PlannedPage, at: usize| {
        let photos = page.photos.iter();
        photos.filter(|photo| side[photo] == at).count()
    };
    let photos: usize = pages.iter().map(|page| page.photos.len()).sum();
    for at in 0..2 {
        let left = left.iter();
        let left = left.filter(|photo| side[photo] != at && good.contains(photo));
        if left.count() < ENOUGH_LEFT {
            continue;
        }
        let most = pages.iter().filter(|p| 2 * of_side(p, at) > p.photos.len());
        let (most, all) = (most.count(), pages.len());
        assert!(3 * most <= 2 * all, "side {at}: {most} of {all} pages");
        let of_side: usize = pages.iter().map(|page| of_side(page, at)).sum();
        assert!(
            3 * of_side <= 2 * photos,
            "side {at}: {of_side} of {photos}"
        );
    }
}
