//! What of a photo is seen in a field, and what of it goes on into the bleed.

use super::Shot;
use super::fields::{HEIGHT, WIDTH};
use super::frame::{Face, SLACK, Span, common, faces_of, frame, starts};
use crate::picture::{Crop, pixels_per_mm, window};
use crate::templates::Rect;

/// A face this far from an edge of its field, in mm, may come nearer to it down
/// to this: sheets are not cut to the millimetre.
const APART: f32 = 3.0;

/// A photo on a page.
pub(crate) struct Shown {
    /// The field and what of the bleed is beside it, in mm on the page.
    pub(crate) place: Rect,
    /// What of the photo is there: left, top, width and height in pixels. It
    /// may go beyond the photo, but only in the bleed.
    pub(crate) part: [i64; 4],
}

/// Shows in `field` what [`frame`] or the user chose, and around it more of the
/// photo as far as the field is at the edge of the sheet.
///
/// Where the photo has nothing more, it is enlarged by the least possible, so a
/// little less of it is in the field. If that would move a face too near to an
/// edge, the picture stays as it is, and the part goes beyond the photo.
pub(crate) fn shown(shot: &Shot, crop: Option<Crop>, field: Rect, bleed: f32) -> Shown {
    let crop = crop.unwrap_or_else(|| frame(shot, field).crop);
    let [x, y, w, h] = window(shot.width, shot.height, field.w, field.h, crop);
    let at_edge = |is: bool| if is { bleed } else { 0.0 };
    // The fields add up to the sheet but for rounding.
    let [left, right] = [field.x <= 0.0, field.x + field.w > WIDTH - 0.01].map(at_edge);
    let [above, below] = [field.y <= 0.0, field.y + field.h > HEIGHT - 0.01].map(at_edge);
    let place = Rect {
        x: field.x - left,
        y: field.y - above,
        w: left + field.w + right,
        h: above + field.h + below,
    };
    if bleed <= 0.0 {
        return Shown {
            place,
            part: [x, y, w, h].map(i64::from),
        };
    }

    let [x, y, w, h] = [x, y, w, h].map(|v| v as f32);
    let across = Side {
        whole: shot.width as f32,
        start: x,
        shown: w,
        field: field.w,
        bleed: [left, right],
    };
    let down = Side {
        whole: shot.height as f32,
        start: y,
        shown: h,
        field: field.h,
        bleed: [above, below],
    };
    let mut faces = faces_of(shot);
    faces.retain(|face| across.shows(face.box_x) && down.shows(face.box_y));
    let scale = pixels_per_mm(shot.width, shot.height, place.w, place.h);
    let of = |side: &Side, span: fn(&Face) -> Span| side.enlarged(scale, faces.iter().map(span));
    let enlarged = of(&across, |face| face.box_x).zip(of(&down, |face| face.box_y));
    let ([x, w], [y, h]) = enlarged.unwrap_or_else(|| (across.beyond(), down.beyond()));
    Shown {
        place,
        part: [x, y, w, h],
    }
}

/// A photo in a field along one side, in pixels but for the last two.
struct Side {
    whole: f32,
    /// What the field shows without bleed.
    start: f32,
    shown: f32,
    /// How long the field is, in mm.
    field: f32,
    /// How much of the bleed is before and behind it, in mm.
    bleed: [f32; 2],
}

impl Side {
    fn shows(&self, face: Span) -> bool {
        let (first, last) = starts(face, self.shown);
        (first..=last).contains(&self.start)
    }

    /// Start and length of what is shown with the bleed, with `scale` pixels on
    /// a millimetre: about the same middle of the field, and all `faces` as far
    /// from its edges as they were, or `APART`. `None` if that cannot be.
    fn enlarged(&self, scale: f32, faces: impl Iterator<Item = Span>) -> Option<[i64; 2]> {
        let [before, behind] = self.bleed.map(|bleed| bleed * scale);
        let field = self.field * scale;
        let part = (before + field + behind).round().clamp(1.0, self.whole);
        let was = self.shown / self.field;
        let kept = |pixels: f32| (pixels / was).clamp(0.0, APART) * scale;
        let mut range = (0.0, self.whole - part);
        for (from, to) in faces {
            let first = to + kept(self.start + self.shown - to) - field - before;
            let last = from - kept(from - self.start) - before;
            // Not refused for what is lost by rounding.
            range = common(range, ((first - SLACK).ceil(), (last + SLACK).floor()))?;
        }
        let same_middle = self.start + (self.shown - field) / 2.0 - before;
        let start = same_middle.clamp(range.0, range.1).round();
        Some([start as i64, part as i64])
    }

    /// The same without enlarging anything, wherever that ends.
    fn beyond(&self) -> [i64; 2] {
        let scale = self.shown / self.field;
        let [before, behind] = self.bleed.map(|bleed| (bleed * scale).round());
        let start = self.start - before;
        [start as i64, (before + self.shown + behind) as i64]
    }
}

#[cfg(test)]
mod tests;
