//! The photos of the cover, of the page with the numbers and of the openers.

use super::*;

/// A chapter of three days with ten middling landscape photos each.
fn middling() -> Sample {
    let mut sample = sample(ReviewKind::Outdoor);
    sample.chapter(Journey, &row(date(2, 2), 3, Mountains, 10));
    for number in 0..30 {
        mark(&mut sample, number, 5.0 + number as f32 / 100.0);
        sample.change(number, |known| known.measured.sharpness = 1.0);
    }
    sample
}

fn mark(sample: &mut Sample, number: usize, mark: f32) {
    sample.change(number, |known| {
        known.mark = known.mark.map(|judged| Judgement { mark, ..judged });
    });
}

fn upright(sample: &mut Sample, number: usize) {
    sample.change(number, |known| {
        (known.measured.width, known.measured.height) = (2700, 3600);
    });
}

fn id(number: usize) -> Option<Uuid> {
    Some(Uuid::from_u128(number as u128 + 1))
}

#[test]
fn the_cover_has_the_best_landscape_photo() {
    let mut sample = middling();
    mark(&mut sample, 7, 8.0);
    mark(&mut sample, 12, 9.0);
    assert_eq!(plan(&sample).cover, id(12));
    upright(&mut sample, 12);
    assert_eq!(plan(&sample).cover, id(7));
    // Uprights only if there is nothing else.
    for number in 0..30 {
        upright(&mut sample, number);
    }
    assert_eq!(plan(&sample).cover, id(12));
}

#[test]
fn the_cover_shows_somebody_chosen() {
    let mut sample = middling();
    mark(&mut sample, 7, 9.0);
    sample.change(20, |known| known.offer.persons = vec![EMMA]);
    sample.change(21, |known| known.offer.persons = vec![OMA]);
    assert_eq!(plan(&sample).cover, id(7));
    sample.order.persons = vec![EMMA];
    assert_eq!(plan(&sample).cover, id(20));
    upright(&mut sample, 20);
    assert_eq!(plan(&sample).cover, id(20));
}

#[test]
fn a_day_without_a_tick_gives_no_cover() {
    let mut sample = middling();
    mark(&mut sample, 12, 9.0);
    sample.outline.chapters[0].days[1].ticked = false;
    let plan = plan(&sample);
    check(&sample, &plan);
    assert!(plan.cover.is_some() && plan.cover != id(12));
}

#[test]
fn no_face_is_cut_on_the_large_fields() {
    let mut sample = rich(Extent::Normal);
    // The best have somebody at both ends.
    for number in 0..sample.known.len() {
        if number % 3 == 0 {
            sample.change(number, |known| {
                known.offer.faces = vec![[0.02, 0.4, 0.1, 0.12], [0.88, 0.4, 0.1, 0.12]];
                known.mark = known.mark.map(|j| Judgement { mark: 9.0, ..j });
            });
        }
    }
    let plan = plan(&sample);
    check(&sample, &plan);
    let large = plan.chapters.iter().filter_map(|c| c.opener);
    let large: Vec<Uuid> = large.chain(plan.cover).chain(plan.numbers).collect();
    assert_eq!(large.len(), 8);
    assert!(large.iter().all(|id| !(id.as_u128() - 1).is_multiple_of(3)));
    // On the pages they are whole, too.
    for page in plan.chapters.iter().flat_map(|c| &c.pages) {
        let fields = fields_in(page.cut, 186.0, 1.6);
        for (id, field) in page.photos.iter().zip(fields) {
            assert_eq!(
                frame(&shot(&sample, *id), field).harmed,
                0,
                "{:?}",
                page.cut
            );
        }
    }
}

#[test]
fn the_narrow_field_beside_the_numbers_has_an_upright_photo() {
    let mut sample = middling();
    upright(&mut sample, 3);
    mark(&mut sample, 3, 5.25);
    assert_eq!(plan(&sample).numbers, id(3));
}

#[test]
fn the_cover_does_not_take_the_only_photo_of_a_day() {
    let mut sample = sample(ReviewKind::Outdoor);
    let mut days = row(date(2, 2), 3, Mountains, 10);
    days[1].2 = 1;
    sample.chapter(Journey, &days);
    for number in 0..21 {
        mark(&mut sample, number, 6.0 + number as f32 / 100.0);
        sample.change(number, |known| known.measured.sharpness = 1.0);
    }
    mark(&mut sample, 10, 6.9);
    let plan = plan(&sample);
    check(&sample, &plan);
    assert!(plan.cover.is_some() && plan.cover != id(10));
    assert!(standing(&plan).contains(&id(10).unwrap()));
}

#[test]
fn rather_an_upright_cover_than_a_day_without_its_photo() {
    let mut sample = sample(ReviewKind::Outdoor);
    let mut days = row(date(2, 2), 3, Mountains, 10);
    days[1].2 = 1;
    sample.chapter(Journey, &days);
    sample.order.persons = vec![EMMA];
    for number in [4, 10] {
        sample.change(number, |known| known.offer.persons = vec![EMMA]);
        mark(&mut sample, number, if number == 10 { 9.0 } else { 5.0 });
    }
    upright(&mut sample, 4);
    assert_eq!(plan(&sample).cover, id(4));
    // But not one without anybody chosen.
    sample.change(4, |known| known.offer.persons.clear());
    assert_eq!(plan(&sample).cover, id(10));
}

#[test]
fn the_page_with_the_numbers_needs_something_to_count() {
    let mut sample = middling();
    assert!(plan(&sample).numbers.is_some());
    sample.input.tours[0].standing = Standing::PartlyCar;
    assert_eq!(plan(&sample).numbers, None);
    sample.input.flights = vec![flight(3, date(2, 3), HOME)];
    assert!(plan(&sample).numbers.is_some());
}

pub(super) fn shot(sample: &Sample, id: Uuid) -> Shot {
    let known = sample.known.iter().find(|known| known.offer.id == id);
    let Known {
        offer, measured, ..
    } = known.unwrap();
    Shot {
        id,
        width: measured.width,
        height: measured.height,
        middle: measured.middle,
        faces: offer.faces.clone(),
        weight: 1.0,
    }
}
