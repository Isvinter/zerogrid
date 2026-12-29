//! Tiny faces in the background.

use super::*;

const MAIN: [f32; 4] = [0.40, 0.3, 0.24, 0.4];
/// Beside it, where a narrow field with all the air of the main face ends.
const STRANGER: [f32; 4] = [0.23, 0.6, 0.03, 0.05];

#[test]
fn a_stranger_who_is_cut_harms_little() {
    let narrow = field(Cut::ThreeTall, 0);
    let framed = |faces: &[[f32; 4]]| frame(&shot(WIDE, faces), narrow);
    let (alone, with) = (framed(&[MAIN]), framed(&[STRANGER, MAIN]));
    assert_eq!((alone.harmed, alone.strangers), (0, 0));
    assert_eq!((with.harmed, with.strangers), (0, 1));
    assert_eq!(with.crop, alone.crop);
    // Whoever is not much smaller than the main face is none.
    let other = framed(&[MAIN, [0.0, 0.3, 0.12, 0.2]]);
    assert_eq!((other.harmed, other.strangers), (1, 0));
}

/// What faces cost on a photo of a third of a sheet, beside two others.
fn cost_of(faces: &[[f32; 4]]) -> f32 {
    let others = [shot(TALL, &[]), shot(TALL, &[])];
    let cost = |first| arrange(&[&[first][..], &others].concat(), Cut::ThreeTall).1;
    cost(shot(WIDE, faces)) - cost(shot(WIDE, &[]))
}

#[test]
fn a_cut_stranger_costs_less_than_a_squeezed_selfie_and_more_than_no_air() {
    let small = [0.45, 0.4, 0.06, 0.1];
    assert!(cost_of(&[small]).abs() < 0.001);
    let stranger = cost_of(&[small, [0.05, 0.5, 0.015, 0.025]]);
    let selfie = cost_of(&[[0.38, 0.35, 0.24, 0.4]]);
    assert!(selfie > 5.0 * stranger, "{selfie} {stranger}");
    let all_air = TIGHT * (ABOVE + BELOW);
    assert!(stranger > all_air, "{stranger}");
    // In a crowd some are always cut.
    let crowd: Vec<[f32; 4]> = (0..12)
        .map(|i| [0.02 + 0.08 * i as f32, 0.6, 0.015, 0.025])
        .chain([small])
        .collect();
    assert!(selfie > 5.0 * cost_of(&crowd));
}

#[test]
fn a_selfie_keeps_the_wide_field_beside_a_crowd() {
    let selfie = shot(TALL, &[[0.3, 0.3, 0.4, 0.38]]);
    let main = [0.45, 0.3, 0.08, 0.12];
    let ends = [[0.02, 0.5, 0.02, 0.03], [0.96, 0.5, 0.02, 0.03]];
    let crowd = shot(WIDE, &[&[main][..], &ends].concat());
    for shots in [[crowd.clone(), selfie.clone()], [selfie, crowd]] {
        let at = arrange(&shots, Cut::WideLeft).0[0];
        assert_eq!(shots[at].faces.len(), 1);
    }
}
