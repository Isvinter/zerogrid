//! Where there are few photos, or none.

use super::*;

#[test]
fn an_empty_month_takes_a_photo_of_the_next_one_and_says_so() {
    let mut known = rich(1);
    known.retain(|known| u8::from(known.offer.taken.date().month()) != 7);
    let plan = planned(&known, &wanted(&[EMMA]));
    let sheet = &plan.sheets[6];
    assert_eq!(sheet.photos.len(), 1);
    let (year, month) = sheet.photos[0].from.unwrap();
    let taken = find(&known, sheet.photos[0].id).offer.taken.date();
    assert_eq!((year, month), (taken.year(), u8::from(taken.month())));
    assert!([6, 8].contains(&month));
    let others = (0..12).filter(|&i| i != 6).map(|i| &plan.sheets[i]);
    let mut photos = others.flat_map(|sheet| &sheet.photos);
    assert!(photos.all(|photo| photo.from.is_none()));
    let all = standing(&plan);
    assert_eq!(all.iter().collect::<HashSet<_>>().len(), all.len());
}

#[test]
fn a_month_keeps_its_only_photo() {
    // June has one, May five, July none.
    let may = (0..5).map(|i| offer(10 + i, at(2027, 5, 1 + 5 * i as u8, 600)));
    let june = offer(1, at(2027, 6, 1, 600));
    let known: Vec<Known> = may.chain([june]).map(known).collect();
    let plan = planned(&known, &wanted(&[]));
    assert_eq!(plan.sheets[5].photos[0].id, id(1));
    assert_eq!(plan.sheets[5].photos[0].from, None);
    assert_eq!(plan.sheets[6].photos[0].from, Some((2027, 5)));
    assert!(!plan.sheets[4].photos.is_empty());
    assert!(plan.sheets[8].photos.is_empty());
}

#[test]
fn an_only_photo_is_not_lent_for_the_sake_of_the_cuts() {
    // August has one, July none; June and September have one as well, so that
    // on its own sheet it looks like its neighbours.
    let only = |month: u8| of(&[EMMA], usize::from(month), at(2027, month, 5, 600));
    for months in [
        &[8_u8, 9][..],
        &[8, 9, 10],
        &[6, 8, 9, 10],
        &[1, 2, 3, 8, 9, 10, 11],
    ] {
        let known: Vec<Known> = months.iter().map(|&month| only(month)).collect();
        let plan = planned(&known, &wanted(&[EMMA]));
        for &month in months {
            let sheet = &plan.sheets[usize::from(month) - 1];
            assert_eq!(sheet.photos.len(), 1, "{months:?}, {month}");
            assert_eq!(sheet.photos[0].from, None);
        }
    }
}

#[test]
fn an_empty_sheet_takes_a_photo_its_neighbour_can_replace() {
    // For the sheet of April only photo 1 is listed, which stands on that of
    // March at first; there photo 2 can take its place, although nobody would
    // add it for itself: its faces are cut in each field. The others are for
    // the cover and December.
    let mut poor = marked(1.0, of(&[EMMA], 2, at(2027, 3, 9, 600)));
    poor.offer.faces = vec![[0.0, 0.0, 0.1, 0.12], [0.9, 0.88, 0.1, 0.12]];
    let known = [
        marked(9.0, of(&[EMMA], 1, at(2027, 3, 5, 600))),
        poor,
        marked(5.0, of(&[EMMA, OMA], 3, at(2027, 12, 9, 600))),
        marked(5.0, of(&[EMMA, OMA], 4, at(2027, 12, 19, 600))),
    ];
    let mut lists: [Vec<Uuid>; 12] = Default::default();
    (lists[2], lists[3]) = (vec![id(1), id(2)], vec![id(1)]);
    lists[11] = vec![id(3), id(4)];
    let plan = plan(&known, &lists, &wanted(&[EMMA, OMA]));
    assert_eq!(plan.sheets[2].photos[0].id, id(2));
    assert_eq!(plan.sheets[3].photos[0].id, id(1));
}

#[test]
fn the_best_photo_stays_in_its_own_month() {
    let june = |number, mark| {
        let taken = at(2027, 6, number as u8, 600);
        marked(mark, of(&[EMMA], number, taken))
    };
    let known = [june(1, 3.0), june(2, 8.0), june(3, 2.0)];
    let plan = planned(&known, &wanted(&[EMMA]));
    let on = |i: usize| plan.sheets[i].photos.iter().any(|photo| photo.id == id(2));
    assert!(on(5) || plan.cover == Some(id(2)));
    assert!(!on(4) && !on(6));
}

#[test]
fn a_single_photo_is_used_once() {
    let known = [of(&[EMMA], 1, at(2027, 5, 10, 600))];
    let plan = planned(&known, &wanted(&[EMMA]));
    assert_eq!(standing(&plan), [id(1)]);
    for sheet in &plan.sheets {
        assert!(sheet.photos.len() == 1 || sheet.cut == Cut::One);
        assert!(sheet.spare.is_empty());
    }
}

#[test]
fn without_photos_all_fields_are_empty() {
    let nothing = planned(&[], &wanted(&[EMMA]));
    assert_eq!(nothing.cover, None);
    assert!(nothing.sheets.iter().all(|sheet| sheet.photos.is_empty()));
    // Listed, but the files are gone.
    let lists = std::array::from_fn(|i| vec![id(i)]);
    assert_eq!(plan(&[], &lists, &wanted(&[EMMA])), nothing);
}

#[test]
fn a_thin_month_has_fewer_photos() {
    let mut known = rich(2);
    let march = |known: &Known| u8::from(known.offer.taken.date().month()) == 3;
    let mut left = 2;
    known.retain(|known| {
        let keep = !march(known) || left > 0;
        left -= usize::from(march(known) && keep);
        keep
    });
    let plan = planned(&known, &wanted(&[]));
    let photos = &plan.sheets[2].photos;
    assert!((1..=2).contains(&photos.len()));
    assert!(photos.iter().all(|photo| photo.from.is_none()));
}

#[test]
fn a_thin_year_is_filled_as_well_as_it_can_be() {
    for seed in 0..60 {
        // Up to four photos a month, some upright, of two years; in every other
        // calendar some months have none.
        let least = seed % 2;
        let photos = |month| least + mixed(seed * 100 + month) as usize % (5 - least);
        let known: Vec<Known> = (0..12)
            .flat_map(|month| (0..photos(month)).map(move |i| (month, i)))
            .map(|(month, i)| {
                let chance = mixed(seed * 7000 + month * 10 + i);
                let day = 1 + (chance % 28) as u8;
                let taken = at(2026 + (chance >> 8) as i32 % 2, 1 + month as u8, day, 600);
                let photo = known(offer(month * 10 + i, taken));
                if chance >> 20 & 1 == 0 {
                    upright(photo)
                } else {
                    photo
                }
            })
            .collect();
        let plan = planned(&known, &wanted(&[]));
        let all = standing(&plan);
        assert_eq!(all.iter().collect::<HashSet<_>>().len(), all.len());
        for (month, sheet) in plan.sheets.iter().enumerate() {
            let borrowed = sheet.photos.iter().filter(|photo| photo.from.is_some());
            if photos(month) > 0 {
                assert!(!sheet.photos.is_empty(), "{seed}, {month}");
                assert_eq!(borrowed.count(), 0);
            }
            // Two months with a photo each cannot differ, and lending takes some.
            if least == 1 && month < 11 && photos(month).max(photos(month + 1)) > 2 {
                assert!(
                    !sheet.cut.alike(plan.sheets[month + 1].cut),
                    "{seed}, {month}"
                );
            }
        }
    }
}

#[test]
fn odd_numbers_are_no_trouble() {
    let mut known = rich(6);
    for (i, photo) in known.iter_mut().enumerate() {
        match i % 5 {
            0 => photo.measured.sharpness = f32::NAN,
            1 => photo.measured.exposure = f32::NAN,
            2 => photo.mark.as_mut().unwrap().mark = f32::NAN,
            3 => photo.mark = None,
            _ => photo.offer.faces.push([f32::NAN, 0.0, 0.0, -1.0]),
        }
    }
    known[7].measured.width = 0;
    let plan = planned(&known, &wanted(&[EMMA]));
    assert!(!standing(&plan).contains(&id(7)));
    let few = Wanted {
        first: (2028, 0),
        persons: vec![EMMA, EMMA],
    };
    planned(&known[..40], &few);
}
