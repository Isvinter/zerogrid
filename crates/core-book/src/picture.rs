//! Photos for the pages: upright sRGB copies of a fixed size, what the
//! selection needs to know about them, and the part a place on a page shows.

use std::io::{Cursor, Write};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};

use image::codecs::jpeg::{JpegDecoder, JpegEncoder};
use image::imageops::{self, FilterType};
use image::{DynamicImage, GrayImage, ImageDecoder, ImageError, RgbImage};
use moxcms::{ColorProfile, DataColorSpace, Layout, TransformOptions};
use picture_tools::{Failed, Format, TOOLS, Tools, color_profile, run, upright};
use serde::{Deserialize, Serialize};

use crate::BookError;
use crate::folders::part_of;
use crate::source::Photo;
use crate::work::{Done, Halt, Run, Stage};

/// The longer side of a book copy, at most: 300 dpi across a page of 297 mm.
/// JPEG has no word for the YUV matrix and is read as BT.601, so what comes
/// with another one (BT.709 and the like) is converted, also if not resized.
const FIT: &str = concat!(
    r"scale=w=min(3600\,iw):h=min(3600\,ih):force_original_aspect_ratio=decrease",
    ":out_color_matrix=bt601:out_range=full,setsar=1"
);
const COPY_QUALITY: u8 = 92;
const CUT_QUALITY: u8 = 90;
/// The longer side of a picture for a model, at most.
const MODEL_SIDE: u32 = 896;
/// As the small pictures of the photos of a tour in Base.
const THUMB_SIDE: u32 = 240;
/// Of both.
const SMALL_QUALITY: u8 = 85;
/// The longer side of the picture the sharpness is measured on.
const SHARPNESS_SIDE: u32 = 512;
/// The most photos that are worked on at a time; each may take 30 MB.
pub(crate) const MAX_THREADS: usize = 4;
pub(crate) const MM_PER_INCH: f32 = 25.4;
const NOT_READ: &str = "it cannot be read or is no picture of a known format";
const NOT_DECODED: &str = "it cannot be decoded";

/// What the selection needs to know about a book copy.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Measured {
    pub width: u32,
    pub height: u32,
    /// The higher, the more fine detail.
    pub sharpness: f32,
    /// From 0, all black or white, to 1, nothing clipped.
    pub exposure: f32,
    /// Which of two neighbouring places of a 9 x 8 grey version is brighter.
    pub print: u64,
    /// The middle, from 0 to 1, of the part to show of a landscape photo that
    /// loses something above and below in a [`WIDE`] place.
    pub middle: f32,
}

/// The shape, width by height, of a place a landscape photo is trimmed for.
pub(crate) const WIDE: f32 = 1.75;
/// The squares, in pixels, in which detail is looked for.
const DETAIL_SIDE: u32 = 8;
/// How much more detail counts above than below: summits and heads are there.
const ABOVE: f32 = 1.5;
/// The share of the height left free above that.
const AIR: f32 = 0.02;

impl Measured {
    pub fn portrait(&self) -> bool {
        self.height > self.width
    }

    /// Whether the two show much the same view.
    pub fn alike(&self, other: &Measured) -> bool {
        (self.print ^ other.print).count_ones() <= 10
    }
}

/// Where the visible part of a photo is centred, each from 0 to 1.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Crop {
    pub x: f32,
    pub y: f32,
}

impl Default for Crop {
    fn default() -> Self {
        Crop { x: 0.5, y: 0.5 }
    }
}

/// Writes an upright sRGB JPEG of `source` to `target`, its longer side at
/// most 3600 px, never larger than it is, without what the camera wrote about
/// it. `source` is only read; `target` is there only when complete. The error
/// does not name a folder.
pub fn copy_for_book(source: &Path, target: &Path) -> Result<Measured, BookError> {
    let image = read_upright(source)?;
    let bytes = encode(&image, COPY_QUALITY)?;
    write_whole(target, &bytes)
        .map_err(|e| BookError::Io(format!("the copy of a photo cannot be written: {e}")))?;
    Ok(measure(&image))
}

/// Writes the whole file or leaves the old one.
pub(crate) fn write_whole(target: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let part = part_of(target);
    let written = std::fs::File::create(&part)
        .and_then(|mut file| {
            file.write_all(bytes)?;
            file.sync_all()
        })
        .and_then(|()| std::fs::rename(&part, target));
    if written.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    written
}

/// The pixels of `source`, upright, made smaller and in sRGB.
fn read_upright(source: &Path) -> Result<RgbImage, BookError> {
    let format = Format::of(source).ok_or_else(|| picture_error(NOT_READ))?;
    if format == Format::Jpeg {
        let jpeg = std::fs::read(source).map_err(|_| picture_error(NOT_READ))?;
        if !is_whole(&jpeg) {
            return Err(picture_error(NOT_DECODED));
        }
    }
    let (mut image, mut profile) = converted(source, format, FIT, true, TOOLS)?;
    match format {
        Format::Jpeg => {}
        // ffmpeg loses the profile where it puts tiles together.
        Format::Heif => profile = color_profile(source).or(profile),
        // And where it lays a picture over white; so ask once without that.
        Format::Png | Format::Webp => {
            profile = profile.or_else(|| kept_profile(source, format, TOOLS));
        }
    }
    if let Some(profile) = profile {
        to_srgb(&mut image, &profile);
    }
    Ok(image)
}

/// Whether the picture of a JPEG goes on to its end. ffmpeg would fill the rest
/// of one that does not with grey, and say nothing. What is behind the end does
/// not count: phones put films there.
fn is_whole(jpeg: &[u8]) -> bool {
    let mut rest = jpeg;
    // From marker to marker; between them are the pixels.
    while let Some(at) = rest.iter().position(|&byte| byte == 0xFF) {
        rest = &rest[at + 1..];
        match rest {
            [0xD9, ..] => return true,
            // A fill byte, a 0xFF among the pixels, or a marker without a length.
            [0xFF | 0 | 1 | 0xD0..=0xD8, ..] | [] => {}
            // Its content may have an end too, that of a small preview.
            [_, high, low, ..] => {
                let length = usize::from(u16::from_be_bytes([*high, *low]));
                rest = rest.get(1 + length..).unwrap_or_default();
            }
            _ => return false,
        }
    }
    false
}

/// The colour profile ffmpeg keeps where nothing is done to `source`; `None`
/// also if that fails, as the picture itself is there already.
fn kept_profile(source: &Path, format: Format, tools: Tools<'_>) -> Option<Vec<u8>> {
    converted(source, format, "scale=1:1", false, tools).ok()?.1
}

/// What ffmpeg makes of `source`, and the colour profile it kept.
fn converted(
    source: &Path,
    format: Format,
    filter: &str,
    on_white: bool,
    tools: Tools<'_>,
) -> Result<(RgbImage, Option<Vec<u8>>), BookError> {
    let mut command = upright(source, format, Some(filter), on_white, tools).map_err(tool_error)?;
    command.args(["-pix_fmt", "yuvj444p", "-q:v", "2"]);
    command.args(["-c:v", "mjpeg", "-f", "image2pipe", "-"]);
    let jpeg = run(&mut command, tools.limit).map_err(tool_error)?;
    decode(&jpeg)
}

/// The messages of ffmpeg and ffprobe name the whole path, so they are left
/// out.
fn tool_error(failed: Failed) -> BookError {
    match failed {
        // No fault of the picture.
        Failed::Start(text) | Failed::Stopped(text) => BookError::Io(text),
        Failed::TooLong(text) => BookError::Picture(text),
        Failed::Picture(_) => picture_error(NOT_DECODED),
    }
}

fn picture_error(reason: &str) -> BookError {
    BookError::Picture(reason.to_owned())
}

fn image_error(error: ImageError) -> BookError {
    BookError::Picture(error.to_string())
}

/// The pixels of a JPEG and its colour profile.
fn decode(jpeg: &[u8]) -> Result<(RgbImage, Option<Vec<u8>>), BookError> {
    let mut decoder = JpegDecoder::new(Cursor::new(jpeg)).map_err(image_error)?;
    // A damaged profile is as good as none.
    let profile = decoder.icc_profile().ok().flatten();
    let image = DynamicImage::from_decoder(decoder).map_err(image_error)?;
    Ok((image.into_rgb8(), profile))
}

/// Converts from the colours of `profile` to sRGB. A profile that cannot be
/// used for these pixels leaves them as they are.
fn to_srgb(image: &mut RgbImage, profile: &[u8]) {
    let Ok(profile) = ColorProfile::new_from_slice(profile) else {
        return;
    };
    if profile.color_space != DataColorSpace::Rgb {
        return;
    }
    let Ok(transform) = profile.create_transform_8bit(
        Layout::Rgb,
        &ColorProfile::new_srgb(),
        Layout::Rgb,
        TransformOptions::default(),
    ) else {
        return;
    };
    let mut converted = vec![0; image.as_raw().len()];
    if transform.transform(image.as_raw(), &mut converted).is_ok() {
        image.copy_from_slice(&converted);
    }
}

pub(crate) fn encode(image: &RgbImage, quality: u8) -> Result<Vec<u8>, BookError> {
    let mut bytes = Vec::new();
    JpegEncoder::new_with_quality(&mut bytes, quality)
        .encode_image(image)
        .map_err(image_error)?;
    Ok(bytes)
}

fn measure(image: &RgbImage) -> Measured {
    let grey = imageops::grayscale(image);
    let clipped = grey
        .pixels()
        .filter(|p| !(5..=250).contains(&p.0[0]))
        .count();
    let (width, height) = image.dimensions();
    let longer = width.max(height);
    let resized;
    let small = if longer > SHARPNESS_SIDE {
        let (width, height) = scaled(width, height, SHARPNESS_SIDE);
        resized = imageops::resize(&grey, width, height, FilterType::Triangle);
        &resized
    } else {
        &grey
    };
    Measured {
        width,
        height,
        sharpness: sharpness(small),
        exposure: 1.0 - clipped as f32 / (grey.len().max(1)) as f32,
        print: difference_hash(small),
        middle: middle(small),
    }
}

/// The size of the same shape with this `longer` side.
fn scaled(width: u32, height: u32, longer: u32) -> (u32, u32) {
    let side = |side: u32| {
        let scaled = u64::from(side) * u64::from(longer) / u64::from(width.max(height).max(1));
        u32::try_from(scaled).unwrap_or(longer).max(1)
    };
    (side(width), side(height))
}

/// Finds [`Measured::middle`]: what is cut off has as little detail as can be,
/// so sky and even snow go first. A row counts as much as its most detailed
/// square: the tip of a summit is small, too.
fn middle(grey: &GrayImage) -> f32 {
    let (width, height) = grey.dimensions();
    let kept = (width as f32 / WIDE).round() as u32;
    if width <= height || kept >= height {
        return 0.5;
    }
    let detail = |left: u32, top: u32| {
        let square = imageops::crop_imm(grey, left, top, DETAIL_SIDE, DETAIL_SIDE).to_image();
        sharpness(&square).sqrt()
    };
    let rows: Vec<f32> = (0..height / DETAIL_SIDE)
        .map(|row| {
            (0..width / DETAIL_SIDE)
                .map(|column| detail(column * DETAIL_SIDE, row * DETAIL_SIDE))
                .fold(0.0, f32::max)
        })
        .collect();
    let steps = (height - kept).div_ceil(DETAIL_SIDE) as usize;
    let lost = |above: usize| {
        let below = rows.len().saturating_sub(steps - above);
        ABOVE * rows[..above.min(rows.len())].iter().sum::<f32>()
            + rows[below..].iter().sum::<f32>()
    };
    // Of equal ones that nearest to the middle.
    let best = (0..=steps).min_by(|&a, &b| {
        let off = |above: usize| (2 * above).abs_diff(steps);
        lost(a).total_cmp(&lost(b)).then(off(a).cmp(&off(b)))
    });
    let share = best.unwrap_or(0) as f32 / steps.max(1) as f32;
    // A summit just below the edge looks cut off.
    let start = (share * (height - kept) as f32 - AIR * height as f32).max(0.0);
    (start + kept as f32 / 2.0) / height as f32
}

/// The variance of the Laplacian; 0 for a picture without an inner pixel.
fn sharpness(grey: &GrayImage) -> f32 {
    let (width, height) = grey.dimensions();
    let at = |x, y| f64::from(grey.get_pixel(x, y).0[0]);
    let (mut count, mut sum, mut squares) = (0_u32, 0.0, 0.0);
    for y in 1..height.saturating_sub(1) {
        for x in 1..width.saturating_sub(1) {
            let around = at(x - 1, y) + at(x + 1, y) + at(x, y - 1) + at(x, y + 1);
            let value = around - 4.0 * at(x, y);
            count += 1;
            sum += value;
            squares += value * value;
        }
    }
    if count == 0 {
        return 0.0;
    }
    let mean = sum / f64::from(count);
    (squares / f64::from(count) - mean * mean) as f32
}

fn difference_hash(grey: &GrayImage) -> u64 {
    let tiny = imageops::resize(grey, 9, 8, FilterType::Triangle);
    let mut print = 0;
    for y in 0..8 {
        for x in 0..8 {
            let brighter = tiny.get_pixel(x, y).0[0] > tiny.get_pixel(x + 1, y).0[0];
            print = print << 1 | u64::from(brighter);
        }
    }
    print
}

/// Makes the copy of each photo as `<id>.jpg` in `dir`, on up to 4 threads,
/// unless it is there and known, or the photo is known as unreadable. Where the
/// photo itself is gone, a copy from before does. Tells the progress after each
/// how many of all are done. `dir` is not made: that of a deleted book must not
/// come back.
pub(crate) fn copy_all(
    photos: &[Photo],
    dir: &Path,
    done: &mut Done,
    run: &Run,
) -> Result<(), Halt> {
    let next = AtomicUsize::new(0);
    let copying = Mutex::new(Copying {
        done,
        copied: 0,
        halt: None,
    });
    let lock = || copying.lock().unwrap_or_else(PoisonError::into_inner);
    std::thread::scope(|scope| {
        for _ in 0..photos.len().min(MAX_THREADS) {
            scope.spawn(|| {
                while let Some(photo) = photos.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let copy = dir.join(format!("{}.jpg", photo.id));
                    let Some(known) = lock().begin(photo, &copy, run) else {
                        break;
                    };
                    let made = (!known).then(|| copy_or_old(&photo.file, &copy));
                    // Held for `keep` and `progress` too: what is kept is whole
                    // and the numbers go upwards.
                    let mut copying = lock();
                    if let Some(made) = made
                        && !copying.finish(photo, made, run)
                    {
                        break;
                    }
                    copying.copied += 1;
                    (run.progress)(Stage::Photos, copying.copied, photos.len());
                }
            });
        }
    });
    let copying = copying.into_inner().unwrap_or_else(PoisonError::into_inner);
    copying.halt.map_or(Ok(()), Err)
}

/// What the threads that copy share.
struct Copying<'a> {
    done: &'a mut Done,
    copied: usize,
    halt: Option<Halt>,
}

impl Copying<'_> {
    /// Whether nothing is left to do for this photo; `None` to stop.
    fn begin(&mut self, photo: &Photo, copy: &Path, run: &Run) -> Option<bool> {
        if self.halt.is_none() {
            self.halt = run.go_on().err();
        }
        if self.halt.is_some() {
            return None;
        }
        let measured = self.done.measured.contains_key(&photo.id) && copy.is_file();
        Some(measured || self.done.unreadable.contains_key(&photo.id))
    }

    /// Notes and keeps what became of a photo; `false` to stop.
    fn finish(&mut self, photo: &Photo, made: Result<Measured, BookError>, run: &Run) -> bool {
        if matches!(self.halt, Some(Halt::Failed(_))) {
            return false;
        }
        let noted = match made {
            Ok(measured) => {
                self.done.measured.insert(photo.id, measured);
                Ok(())
            }
            Err(BookError::Picture(reason)) => {
                self.done.measured.remove(&photo.id);
                let told = format!("{}: {reason}", name_of(photo));
                self.done.unreadable.insert(photo.id, told);
                Ok(())
            }
            // The photo is not to blame, and the next would fare no better.
            Err(other) => Err(other),
        };
        match noted.and_then(|()| (run.keep)(self.done)) {
            Ok(()) => true,
            Err(error) => {
                self.halt = Some(Halt::Failed(error));
                false
            }
        }
    }
}

/// The name of its file; a source that was read back does not know it.
pub(crate) fn name_of(photo: &Photo) -> String {
    let name = photo.file.file_name().map(|name| name.to_string_lossy());
    name.map_or_else(|| "Foto".to_owned(), |name| name.into_owned())
}

/// Copies a photo, or measures the copy from before if that cannot be done.
fn copy_or_old(source: &Path, copy: &Path) -> Result<Measured, BookError> {
    copy_for_book(source, copy).or_else(|error| match error {
        BookError::Picture(_) => read_copy(copy).map(|old| measure(&old)).map_err(|_| error),
        other => Err(other),
    })
}

/// The part of the book copy `copy` that a place of `w_mm` x `h_mm` shows,
/// centred as near to `crop` as the photo allows, as JPEG; with at most `dpi`,
/// never enlarged.
pub fn cut(copy: &Path, w_mm: f32, h_mm: f32, crop: Crop, dpi: f32) -> Result<Vec<u8>, BookError> {
    if ![w_mm, h_mm, dpi].iter().all(|v| v.is_finite() && *v > 0.0) {
        return Err(picture_error("the place for it has no size"));
    }
    let image = read_copy(copy)?;
    let (width, height) = image.dimensions();
    let scale = pixels_per_mm(width, height, w_mm, h_mm);
    let [x, y, part_w, part_h] = window(width, height, w_mm, h_mm, crop);
    let shown = imageops::crop_imm(&image, x, y, part_w, part_h).to_image();
    for_place(shown, w_mm, h_mm, scale, dpi)
}

/// The same for a given part of the copy: left, top, width and height in
/// pixels. What of it is beyond the photo shows the photo as in a mirror.
///
/// The part is only right for the copy it was reckoned for, so one that is not
/// of this `size`, or that is not complete, is an error.
pub(crate) fn cut_part(
    copy: &Path,
    size: (u32, u32),
    [x, y, part_w, part_h]: [i64; 4],
    (w_mm, h_mm): (f32, f32),
    dpi: f32,
) -> Result<Vec<u8>, BookError> {
    let image = read_whole_copy(copy, size)?;
    let (width, height) = size;
    let side = |part: i64, whole: u32| {
        let within = 1..=2 * i64::from(whole);
        let side = within.contains(&part).then_some(part as u32);
        side.ok_or_else(|| picture_error("the part of it has no size"))
    };
    let (shown_w, shown_h) = (side(part_w, width)?, side(part_h, height)?);
    let mirrored = |at: i64, whole: u32| {
        let whole = i64::from(whole);
        let at = if at < 0 { -1 - at } else { at };
        let at = if at < whole { at } else { 2 * whole - 1 - at };
        at.clamp(0, whole - 1) as u32
    };
    let shown = RgbImage::from_fn(shown_w, shown_h, |column, row| {
        let from_left = mirrored(x + i64::from(column), width);
        *image.get_pixel(from_left, mirrored(y + i64::from(row), height))
    });
    let scale = pixels_per_mm(shown_w, shown_h, w_mm, h_mm);
    for_place(shown, w_mm, h_mm, scale, dpi)
}

/// What a place shows, with `scale` pixels on a millimetre, made smaller if it
/// has more than `dpi`.
fn for_place(
    mut shown: RgbImage,
    w_mm: f32,
    h_mm: f32,
    scale: f32,
    dpi: f32,
) -> Result<Vec<u8>, BookError> {
    if scale * MM_PER_INCH > dpi {
        let target = |side_mm: f32| ((side_mm / MM_PER_INCH * dpi).round() as u32).max(1);
        shown = imageops::resize(&shown, target(w_mm), target(h_mm), FilterType::CatmullRom);
    }
    encode(&shown, CUT_QUALITY)
}

/// The pixels of a photo that a place shows: left, top, width and height,
/// centred as near to `crop` as the photo allows.
pub(crate) fn window(width: u32, height: u32, w_mm: f32, h_mm: f32, crop: Crop) -> [u32; 4] {
    let scale = pixels_per_mm(width, height, w_mm, h_mm);
    let part = |side_mm: f32, whole: u32| ((side_mm * scale).round() as u32).clamp(1, whole);
    let (part_w, part_h) = (part(w_mm, width), part(h_mm, height));
    let start = |centre: f32, part: u32, whole: u32| {
        let centre = if centre.is_nan() { 0.5 } else { centre };
        let start = centre.clamp(0.0, 1.0) * whole as f32 - part as f32 / 2.0;
        (start.round().max(0.0) as u32).min(whole - part)
    };
    let x = start(crop.x, part_w, width);
    let y = start(crop.y, part_h, height);
    [x, y, part_w, part_h]
}

/// A small JPEG of a book copy for a model, its longer side at most 896 px,
/// never enlarged and with nothing but the picture in it.
pub fn for_model(copy: &Path) -> Result<Vec<u8>, BookError> {
    smaller(copy, MODEL_SIDE)
}

/// A small JPEG of a book copy to choose it by.
pub fn thumb(copy: &Path) -> Result<Vec<u8>, BookError> {
    smaller(copy, THUMB_SIDE)
}

/// A copy with its longer side at most `side` px.
fn smaller(copy: &Path, side: u32) -> Result<Vec<u8>, BookError> {
    let mut image = read_copy(copy)?;
    let (width, height) = image.dimensions();
    if width.max(height) > side {
        let (width, height) = scaled(width, height, side);
        image = imageops::resize(&image, width, height, FilterType::CatmullRom);
    }
    encode(&image, SMALL_QUALITY)
}

pub(crate) fn read_copy(copy: &Path) -> Result<RgbImage, BookError> {
    Ok(decode(&bytes_of(copy)?)?.0)
}

/// The same, but an error if the copy is not of this `size` or not complete.
pub(crate) fn read_whole_copy(copy: &Path, size: (u32, u32)) -> Result<RgbImage, BookError> {
    let jpeg = bytes_of(copy)?;
    // The decoder fills up what is missing with grey, and says nothing.
    if !jpeg.ends_with(&[0xFF, 0xD9]) {
        return Err(picture_error("the copy of a photo is not complete"));
    }
    let image = decode(&jpeg)?.0;
    if image.dimensions() != size {
        return Err(picture_error("the copy of a photo has another size"));
    }
    Ok(image)
}

/// Whether these bytes are a complete JPEG that can be drawn.
pub(crate) fn is_jpeg(bytes: &[u8]) -> bool {
    is_whole(bytes) && decode(bytes).is_ok()
}

pub(crate) fn bytes_of(copy: &Path) -> Result<Vec<u8>, BookError> {
    std::fs::read(copy)
        .map_err(|e| BookError::Io(format!("the copy of a photo cannot be read: {e}")))
}

/// How many pixels of a photo come on a millimetre of a place it fills.
pub(crate) fn pixels_per_mm(width: u32, height: u32, w_mm: f32, h_mm: f32) -> f32 {
    (width as f32 / w_mm).min(height as f32 / h_mm)
}

/// The resolution a place really gets; 0 for a place without a size.
pub fn dpi_of(measured: &Measured, w_mm: f32, h_mm: f32) -> f32 {
    if !(w_mm > 0.0 && h_mm > 0.0) {
        return 0.0;
    }
    pixels_per_mm(measured.width, measured.height, w_mm, h_mm) * MM_PER_INCH
}

#[cfg(test)]
pub(crate) mod tests {
    use std::io::Cursor;
    use std::path::PathBuf;
    use std::process::Command;
    use std::sync::Mutex;

    use ::exif::experimental::Writer;
    use ::exif::{Field, In, Rational, Tag, Value};
    use image::codecs::jpeg::JpegDecoder;
    use image::{DynamicImage, ImageDecoder, RgbImage};
    use moxcms::{ColorProfile, Layout, TransformOptions};
    use uuid::Uuid;

    use super::*;

    macro_rules! needs_ffmpeg {
        () => {
            if std::process::Command::new("ffmpeg")
                .arg("-version")
                .output()
                .is_err()
            {
                assert!(std::env::var_os("CI").is_none(), "CI needs ffmpeg");
                eprintln!("skipped: ffmpeg is not installed");
                return;
            }
        };
    }
    pub(crate) use needs_ffmpeg;

    /// A picture that ffmpeg draws with `filters`.
    fn made(dir: &Path, name: &str, filters: &str) -> PathBuf {
        let path = dir.join(name);
        // For WebP it would otherwise write an animation of one picture.
        let encoder: &[&str] = match name.ends_with(".webp") {
            true => &["-c:v", "libwebp", "-lossless", "1"],
            false => &[],
        };
        let status = Command::new("ffmpeg")
            .args(["-v", "error", "-y", "-f", "lavfi", "-i", filters])
            .args(["-frames:v", "1", "-q:v", "2"])
            .args(encoder)
            .arg(&path)
            .status()
            .unwrap();
        assert!(status.success());
        path
    }

    fn filled(dir: &Path, name: &str, size: &str, colour: &str) -> PathBuf {
        made(
            dir,
            name,
            &format!("color={colour}:size={size},format=rgb24"),
        )
    }

    /// Copies `source` beside itself.
    fn copied(source: &Path) -> (Measured, PathBuf) {
        let target = source.with_extension("copy.jpg");
        let measured = copy_for_book(source, &target).unwrap();
        (measured, target)
    }

    fn decoded(bytes: &[u8]) -> (RgbImage, Option<Vec<u8>>) {
        let mut decoder = JpegDecoder::new(Cursor::new(bytes)).unwrap();
        let profile = decoder.icc_profile().unwrap();
        let image = DynamicImage::from_decoder(decoder).unwrap();
        (image.into_rgb8(), profile)
    }

    fn pixel(path: &Path, x: u32, y: u32) -> [u8; 3] {
        decoded(&std::fs::read(path).unwrap()).0.get_pixel(x, y).0
    }

    fn close(a: [u8; 3], b: [u8; 3], by: u8) -> bool {
        a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= by)
    }

    /// What `colour` in `profile` is in sRGB.
    fn in_srgb(profile: &ColorProfile, colour: [u8; 3]) -> [u8; 3] {
        let transform = profile
            .create_transform_8bit(
                Layout::Rgb,
                &ColorProfile::new_srgb(),
                Layout::Rgb,
                TransformOptions::default(),
            )
            .unwrap();
        let mut out = [0; 3];
        transform.transform(&colour, &mut out).unwrap();
        out
    }

    /// sRGB with red and blue exchanged: one cannot miss whether it was read.
    fn exchanged() -> ColorProfile {
        let mut profile = ColorProfile::new_srgb();
        std::mem::swap(&mut profile.red_colorant, &mut profile.blue_colorant);
        profile
    }

    /// The JPEG at `path` with the marker segment `marker` after its start.
    fn with_segment(path: &Path, marker: u8, body: &[u8]) {
        let jpeg = std::fs::read(path).unwrap();
        let length = u16::try_from(body.len() + 2).unwrap().to_be_bytes();
        let bytes = [&jpeg[..2], &[0xFF, marker], &length, body, &jpeg[2..]].concat();
        std::fs::write(path, bytes).unwrap();
    }

    fn with_profile(path: &Path, profile: &[u8]) {
        with_segment(path, 0xE2, &[b"ICC_PROFILE\0\x01\x01", profile].concat());
    }

    fn with_exif(path: &Path, fields: &[Field]) {
        let mut writer = Writer::new();
        fields.iter().for_each(|f| writer.push_field(f));
        let mut tiff = Cursor::new(Vec::new());
        writer.write(&mut tiff, false).unwrap();
        with_segment(
            path,
            0xE1,
            &[b"Exif\0\0", tiff.into_inner().as_slice()].concat(),
        );
    }

    fn field(tag: Tag, value: Value) -> Field {
        Field {
            tag,
            ifd_num: In::PRIMARY,
            value,
        }
    }

    fn exif_of(path: &Path) -> Option<::exif::Exif> {
        let bytes = std::fs::read(path).unwrap();
        ::exif::Reader::new()
            .read_from_container(&mut Cursor::new(bytes))
            .ok()
    }

    #[test]
    fn a_wide_gamut_photo_becomes_srgb() {
        needs_ffmpeg!();
        let dir = tempfile::tempdir().unwrap();
        let source = filled(dir.path(), "a.jpg", "64x64", "0xC83C3C");
        let plain = pixel(&source, 32, 32);
        let p3 = ColorProfile::new_display_p3();
        with_profile(&source, &p3.encode().unwrap());
        let (_, copy) = copied(&source);
        let expected = in_srgb(&p3, plain);
        assert!(!close(expected, plain, 6), "{expected:?} {plain:?}");
        let found = pixel(&copy, 32, 32);
        assert!(close(found, expected, 3), "{found:?} {expected:?}");
        assert!(decoded(&std::fs::read(&copy).unwrap()).1.is_none());
    }

    /// A PNG chunk with its length and checksum.
    fn png_chunk(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let crc = body_crc(&[kind, body].concat());
        let length = u32::try_from(body.len()).unwrap().to_be_bytes();
        [&length[..], kind, body, &crc.to_be_bytes()].concat()
    }

    fn body_crc(bytes: &[u8]) -> u32 {
        !bytes.iter().fold(!0_u32, |crc, &byte| {
            (0..8).fold(crc ^ u32::from(byte), |c, _| {
                (c >> 1) ^ (0xEDB8_8320 & (c & 1).wrapping_neg())
            })
        })
    }

    /// `bytes` as a zlib stream without compression.
    fn zlib(bytes: &[u8]) -> Vec<u8> {
        let length = u16::try_from(bytes.len()).unwrap();
        let (mut a, mut b) = (1_u32, 0_u32);
        for &byte in bytes {
            a = (a + u32::from(byte)) % 65521;
            b = (b + a) % 65521;
        }
        let mut out = vec![0x78, 0x01, 0x01];
        out.extend(length.to_le_bytes());
        out.extend((!length).to_le_bytes());
        out.extend(bytes);
        out.extend(((b << 16) | a).to_be_bytes());
        out
    }

    /// PNG and WebP are laid over white, where ffmpeg loses the profile.
    #[test]
    fn png_and_webp_keep_their_profile() {
        needs_ffmpeg!();
        let dir = tempfile::tempdir().unwrap();
        let profile = exchanged().encode().unwrap();

        let png = filled(dir.path(), "a.png", "64x64", "red");
        let bytes = std::fs::read(&png).unwrap();
        let body = [b"icc\0\0".as_slice(), &zlib(&profile)].concat();
        // Behind the signature and the header.
        let chunk = png_chunk(b"iCCP", &body);
        std::fs::write(&png, [&bytes[..33], &chunk, &bytes[33..]].concat()).unwrap();

        let webp = filled(dir.path(), "b.webp", "64x64", "red");
        let bytes = std::fs::read(&webp).unwrap();
        let chunk = |kind: &[u8], body: &[u8]| {
            let length = u32::try_from(body.len()).unwrap().to_le_bytes();
            [kind, &length, body, &[0][..body.len() % 2]].concat()
        };
        // Flags: has a profile. Then width and height, each less one.
        let header = [0x20, 0, 0, 0, 63, 0, 0, 63, 0, 0];
        let inner = [
            b"WEBP".to_vec(),
            chunk(b"VP8X", &header),
            chunk(b"ICCP", &profile),
            bytes[12..].to_vec(),
        ]
        .concat();
        std::fs::write(&webp, chunk(b"RIFF", &inner)).unwrap();

        for source in [png, webp] {
            let (_, copy) = copied(&source);
            let found = pixel(&copy, 32, 32);
            assert!(close(found, [0, 0, 255], 6), "{source:?} {found:?}");
        }
    }

    /// `tiled.heic` of the fixtures with a `colr` box of the body `colour` as a
    /// property of the items `of`: 7 is the whole picture, 1 to 6 are its tiles.
    fn tiled_with_colour(dir: &Path, name: &str, of: &[u16], colour: &[u8]) -> PathBuf {
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/heic/tiled.heic");
        let file = std::fs::read(fixture).unwrap();
        let number = |b: &[u8]| usize::try_from(u32::from_be_bytes(b.try_into().unwrap())).unwrap();
        let boxed = |kind: &[u8], body: &[u8]| {
            let size = u32::try_from(body.len() + 8).unwrap().to_be_bytes();
            [&size[..], kind, body].concat()
        };
        // The boxes in `bytes` as (kind, body).
        let boxes = |mut bytes: &[u8]| {
            let mut found = Vec::new();
            while !bytes.is_empty() {
                let size = number(&bytes[..4]);
                found.push((bytes[4..8].to_vec(), bytes[8..size].to_vec()));
                bytes = &bytes[size..];
            }
            found
        };
        let colr = boxed(b"colr", colour);
        let mut top = boxes(&file);
        let at = top.iter().position(|(kind, _)| kind == b"meta").unwrap();
        let old = top[at].1.clone();
        let mut children = boxes(&old[4..]);
        for (kind, body) in &mut children {
            if kind != b"iprp" {
                continue;
            }
            let mut parts = boxes(body);
            let place = boxes(&parts[0].1).len() + 1;
            parts[0].1.extend(&colr);
            let ipma = &parts[1].1;
            let mut new = ipma[..8].to_vec();
            let mut rest = &ipma[8..];
            while !rest.is_empty() {
                let item = u16::from_be_bytes([rest[0], rest[1]]);
                let (count, entry) = (usize::from(rest[2]), &rest[3..]);
                let more = of.contains(&item);
                new.extend(&rest[..2]);
                new.push(rest[2] + u8::from(more));
                new.extend(&entry[..count]);
                new.extend(more.then(|| u8::try_from(place).unwrap()));
                rest = &entry[count..];
            }
            parts[1].1 = new;
            *body = parts.iter().flat_map(|(k, b)| boxed(k, b)).collect();
        }
        let length = |children: &[(Vec<u8>, Vec<u8>)]| {
            4 + children.iter().map(|(_, b)| b.len() + 8).sum::<usize>()
        };
        let grown = u32::try_from(length(&children) - old.len()).unwrap();
        // The data of the items lie behind the description, which has grown.
        for (kind, body) in &mut children {
            if kind != b"iloc" {
                continue;
            }
            // Behind version, sizes and count: entries of 16 bytes.
            for entry in body[8..].as_chunks_mut::<16>().0 {
                if entry[3] == 0 {
                    let start = u32::from_be_bytes(entry[8..12].try_into().unwrap()) + grown;
                    entry[8..12].copy_from_slice(&start.to_be_bytes());
                }
            }
        }
        let inner: Vec<u8> = children.iter().flat_map(|(k, b)| boxed(k, b)).collect();
        top[at].1 = [&old[..4], &inner].concat();
        let path = dir.join(name);
        let bytes: Vec<u8> = top.iter().flat_map(|(k, b)| boxed(k, b)).collect();
        std::fs::write(&path, bytes).unwrap();
        path
    }

    #[test]
    fn a_tiled_heic_keeps_its_profile() {
        needs_ffmpeg!();
        let dir = tempfile::tempdir().unwrap();
        let profile = exchanged().encode().unwrap();
        for (name, of) in [
            ("grid.heic", &[7_u16][..]),
            ("tiles.heic", &[1, 2, 3, 4, 5, 6]),
        ] {
            let colour = [b"prof", profile.as_slice()].concat();
            let source = tiled_with_colour(dir.path(), name, of, &colour);
            let (measured, copy) = copied(&source);
            assert_eq!((measured.width, measured.height), (144, 100), "{name}");
            // The left half is red above, which the profile makes blue.
            let found = pixel(&copy, 30, 20);
            assert!(close(found, [0, 0, 255], 12), "{name} {found:?}");
        }
    }

    /// JPEG knows no matrix but that of BT.601, so another one is converted.
    #[test]
    fn a_bt709_photo_keeps_its_colours() {
        needs_ffmpeg!();
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("a.avif");
        let status = Command::new("ffmpeg")
            .args(["-v", "error", "-f", "lavfi", "-i"])
            .arg("color=0x3CC83C:size=64x64,format=rgb24")
            .args([
                "-vf",
                "scale=out_color_matrix=bt709:out_range=limited,format=yuv420p",
            ])
            .args(["-colorspace", "bt709", "-color_primaries", "bt709"])
            .args(["-color_trc", "bt709", "-frames:v", "1"])
            .args(["-c:v", "libaom-av1", "-still-picture", "1", "-crf", "0"])
            .arg(&source)
            .status()
            .unwrap();
        if !status.success() {
            eprintln!("skipped: ffmpeg cannot write AVIF");
            return;
        }
        let (_, copy) = copied(&source);
        let found = pixel(&copy, 32, 32);
        assert!(close(found, [60, 200, 60], 4), "{found:?}");
    }

    /// Put together out of tiles that say they are BT.709.
    #[test]
    fn a_bt709_tiled_heic_keeps_its_colours() {
        needs_ffmpeg!();
        let dir = tempfile::tempdir().unwrap();
        let fixture =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/heic/tiled-bt709.heic");
        let source = dir.path().join("a.heic");
        std::fs::copy(fixture, &source).unwrap();
        let (_, copy) = copied(&source);
        // Red above green on the left, as drawn.
        let (red, green) = (pixel(&copy, 30, 20), pixel(&copy, 30, 80));
        assert!(close(red, [255, 0, 0], 5), "{red:?}");
        assert!(close(green, [0, 128, 0], 5), "{green:?}");
    }

    #[test]
    fn an_unusable_profile_leaves_the_pixels() {
        needs_ffmpeg!();
        let dir = tempfile::tempdir().unwrap();
        let mut grey = ColorProfile::new_srgb();
        grey.color_space = moxcms::DataColorSpace::Gray;
        for (name, profile) in [
            ("broken.jpg", vec![7_u8; 200]),
            ("grey.jpg", grey.encode().unwrap()),
        ] {
            let source = filled(dir.path(), name, "64x64", "0xC83C3C");
            let plain = pixel(&source, 32, 32);
            with_profile(&source, &profile);
            let (_, copy) = copied(&source);
            let found = pixel(&copy, 32, 32);
            assert!(close(found, plain, 3), "{name} {found:?} {plain:?}");
        }
    }

    /// The second look for a profile must not cost the photo.
    #[test]
    fn a_failed_look_for_a_profile_finds_none() {
        let tools = Tools {
            ffmpeg: "no-such-ffmpeg-binary",
            ..TOOLS
        };
        assert_eq!(kept_profile(Path::new("a.png"), Format::Png, tools), None);
    }

    #[test]
    fn without_ffmpeg_no_photo_is_to_blame() {
        let tools = Tools {
            ffmpeg: "no-such-program",
            ..TOOLS
        };
        let made = converted(Path::new("a.jpg"), Format::Jpeg, FIT, true, tools);
        assert!(matches!(made, Err(BookError::Io(_))));
    }

    #[test]
    fn a_photo_is_only_to_blame_if_ffmpeg_failed_at_it() {
        let blamed = |failed| matches!(tool_error(failed), BookError::Picture(_));
        assert!(!blamed(Failed::Stopped("killed".into())));
        assert!(blamed(Failed::TooLong("60 s".into())));
        assert!(blamed(Failed::Picture("no picture".into())));
    }

    #[test]
    fn a_turned_photo_is_upright() {
        needs_ffmpeg!();
        let dir = tempfile::tempdir().unwrap();
        // Left red, right blue; turned clockwise, red is on top.
        let source = halves(dir.path(), 40, 20);
        with_exif(&source, &[field(Tag::Orientation, Value::Short(vec![6]))]);
        let (m, copy) = copied(&source);
        assert_eq!((m.width, m.height), (20, 40));
        assert!(m.portrait());
        let (top, bottom) = (pixel(&copy, 10, 8), pixel(&copy, 10, 31));
        assert!(close(top, [255, 0, 0], 12), "{top:?}");
        assert!(close(bottom, [0, 0, 255], 12), "{bottom:?}");
    }

    #[test]
    fn a_large_photo_is_made_smaller_a_small_one_stays() {
        needs_ffmpeg!();
        let dir = tempfile::tempdir().unwrap();
        for (name, size, expected) in [
            ("big.jpg", "4000x3000", (3600, 2700)),
            ("tall.jpg", "1000x7200", (500, 3600)),
            ("small.jpg", "400x300", (400, 300)),
            ("dot.png", "1x1", (1, 1)),
            ("panorama.png", "20000x2", (3600, 2)),
        ] {
            let source = filled(dir.path(), name, size, "gray");
            let (m, copy) = copied(&source);
            assert_eq!((m.width, m.height), expected, "{name}");
            let image = decoded(&std::fs::read(&copy).unwrap()).0;
            assert_eq!(image.dimensions(), expected, "{name}");
            // And such a picture can be cut too.
            let cut = cut(&copy, 100.0, 100.0, Crop::default(), 150.0).unwrap();
            assert!(!cut.is_empty(), "{name}");
        }
    }

    #[test]
    fn the_copy_has_no_place() {
        needs_ffmpeg!();
        let dir = tempfile::tempdir().unwrap();
        let source = filled(dir.path(), "a.jpg", "64x64", "red");
        let degrees =
            |parts: [u32; 3]| Value::Rational(parts.map(|num| Rational { num, denom: 1 }).to_vec());
        with_exif(
            &source,
            &[
                field(Tag::GPSLatitudeRef, Value::Ascii(vec![b"N".to_vec()])),
                field(Tag::GPSLatitude, degrees([47, 1, 0])),
                field(Tag::GPSLongitudeRef, Value::Ascii(vec![b"E".to_vec()])),
                field(Tag::GPSLongitude, degrees([11, 15, 0])),
            ],
        );
        assert!(crate::exif::read_place(&source).is_some());
        let before = std::fs::read(&source).unwrap();
        let (_, copy) = copied(&source);
        assert!(exif_of(&copy).is_none());
        assert!(
            !std::fs::read(&copy)
                .unwrap()
                .windows(4)
                .any(|w| w == b"Exif")
        );
        assert_eq!(std::fs::read(&source).unwrap(), before);
    }

    #[test]
    fn a_blurred_photo_is_less_sharp() {
        needs_ffmpeg!();
        let dir = tempfile::tempdir().unwrap();
        let sharp = made(dir.path(), "a.jpg", "testsrc2=size=1024x768");
        let blurred = made(dir.path(), "b.jpg", "testsrc2=size=1024x768,gblur=sigma=4");
        let (sharp, blurred) = (copied(&sharp).0, copied(&blurred).0);
        assert!(
            sharp.sharpness > 4.0 * blurred.sharpness,
            "{} {}",
            sharp.sharpness,
            blurred.sharpness
        );
    }

    #[test]
    fn clipped_pixels_make_a_worse_exposure() {
        needs_ffmpeg!();
        let dir = tempfile::tempdir().unwrap();
        let half = made(
            dir.path(),
            "half.jpg",
            "color=gray:size=64x64,format=rgb24,drawbox=0:0:32:64:black:fill",
        );
        for (source, expected) in [
            (filled(dir.path(), "gray.jpg", "64x64", "gray"), 1.0),
            (filled(dir.path(), "white.jpg", "64x64", "white"), 0.0),
            (half, 0.5),
        ] {
            let found = copied(&source).0.exposure;
            assert!((found - expected).abs() < 0.02, "{source:?} {found}");
        }
    }

    #[test]
    fn the_same_view_twice_is_alike_another_is_not() {
        needs_ffmpeg!();
        let dir = tempfile::tempdir().unwrap();
        let view = "testsrc2=size=640x480";
        let a = copied(&made(dir.path(), "a.jpg", view)).0;
        let brighter = format!("{view},eq=brightness=0.08");
        let brighter = copied(&made(dir.path(), "b.jpg", &brighter)).0;
        let other = copied(&made(dir.path(), "c.jpg", "mandelbrot=size=640x480")).0;
        assert!(a.alike(&brighter), "{:x} {:x}", a.print, brighter.print);
        assert!(!a.alike(&other), "{:x} {:x}", a.print, other.print);
    }

    #[test]
    fn alike_is_at_most_ten_bits_apart() {
        let of = |print| Measured {
            width: 2,
            height: 1,
            sharpness: 0.0,
            exposure: 1.0,
            print,
            middle: 0.5,
        };
        assert!(of(0).alike(&of(0x3FF)));
        assert!(!of(0).alike(&of(0x7FF)));
        assert!(!of(0).portrait());
    }

    /// A copy of the given size, left half red and right half blue.
    fn halves(dir: &Path, w: u32, h: u32) -> PathBuf {
        let filters = format!(
            "color=red:size={w}x{h},format=rgb24,drawbox={}:0:{}:{h}:blue:fill",
            w / 2,
            w / 2
        );
        made(dir, &format!("halves-{w}x{h}.jpg"), &filters)
    }

    #[test]
    fn a_cut_has_the_shape_of_its_place() {
        needs_ffmpeg!();
        let dir = tempfile::tempdir().unwrap();
        let copy = halves(dir.path(), 4000, 3000);
        let bytes = cut(&copy, 100.0, 100.0, Crop::default(), 150.0).unwrap();
        let (image, profile) = decoded(&bytes);
        assert_eq!(image.dimensions(), (591, 591));
        assert!(profile.is_none());
        // The middle of the picture: red meets blue in the middle of the cut.
        assert!(close(image.get_pixel(280, 300).0, [255, 0, 0], 8));
        assert!(close(image.get_pixel(310, 300).0, [0, 0, 255], 8));
    }

    #[test]
    fn a_cut_is_never_enlarged() {
        needs_ffmpeg!();
        let dir = tempfile::tempdir().unwrap();
        let copy = halves(dir.path(), 400, 300);
        let bytes = cut(&copy, 100.0, 75.0, Crop::default(), 300.0).unwrap();
        assert_eq!(decoded(&bytes).0.dimensions(), (400, 300));
    }

    #[test]
    fn the_crop_stays_inside_the_photo() {
        needs_ffmpeg!();
        let dir = tempfile::tempdir().unwrap();
        let copy = halves(dir.path(), 4000, 3000);
        let at = |x: f32, y: f32| {
            let bytes = cut(&copy, 100.0, 100.0, Crop { x, y }, 150.0).unwrap();
            let image = decoded(&bytes).0;
            assert_eq!(image.dimensions(), (591, 591));
            // Red to the left of where the colours meet, blue to the right.
            (0..591)
                .filter(|&x| image.get_pixel(x, 300).0[0] > 128)
                .count()
        };
        // 3000 of 4000 pixels are shown: 2000 or 1000 of them red.
        let (left, right) = (at(0.0, 0.5), at(1.0, 0.0));
        assert!(left.abs_diff(394) <= 2, "{left}");
        assert!(right.abs_diff(197) <= 2, "{right}");
        assert_eq!(at(-7.0, 9.0), left);
        assert_eq!(at(f32::INFINITY, f32::NEG_INFINITY), right);
        assert_eq!(at(f32::NAN, f32::NAN), at(0.5, 0.5));
    }

    #[test]
    fn a_place_without_a_size_is_an_error() {
        let copy = Path::new("no-such-copy.jpg");
        for (w, h, dpi) in [
            (0.0, 10.0, 150.0),
            (10.0, f32::NAN, 150.0),
            (10.0, 10.0, 0.0),
            (10.0, 10.0, 150.0),
        ] {
            assert!(
                cut(copy, w, h, Crop::default(), dpi).is_err(),
                "{w} {h} {dpi}"
            );
        }
    }

    #[test]
    fn the_resolution_of_a_place_is_that_of_the_part_shown() {
        let photo = Measured {
            width: 3000,
            height: 2000,
            sharpness: 0.0,
            exposure: 1.0,
            print: 0,
            middle: 0.5,
        };
        // The width decides for a flat place, the height for a square one.
        assert!((dpi_of(&photo, 254.0, 25.4) - 300.0).abs() < 0.1);
        assert!((dpi_of(&photo, 254.0, 254.0) - 200.0).abs() < 0.1);
        assert_eq!(dpi_of(&photo, 0.0, 10.0), 0.0);
    }

    fn photo(file: PathBuf) -> Photo {
        Photo {
            id: Uuid::now_v7(),
            file,
            tour: None,
            taken: None,
            place: None,
        }
    }

    #[test]
    fn the_picture_to_choose_by_is_tiny() {
        let dir = tempfile::tempdir().unwrap();
        let copy = dir.path().join("copy.jpg");
        for ((w, h), expected) in [((1800, 1350), (240, 180)), ((90, 120), (90, 120))] {
            let image = RgbImage::from_pixel(w, h, image::Rgb([200, 60, 60]));
            std::fs::write(&copy, encode(&image, 92).unwrap()).unwrap();
            assert_eq!(decoded(&thumb(&copy).unwrap()).0.dimensions(), expected);
        }
        assert!(thumb(&dir.path().join("missing.jpg")).is_err());
    }

    #[test]
    fn the_picture_for_a_model_is_small_and_bare() {
        let dir = tempfile::tempdir().unwrap();
        let sized = |w: u32, h: u32| {
            let path = dir.path().join(format!("{w}x{h}.jpg"));
            let image = RgbImage::from_pixel(w, h, image::Rgb([200, 60, 60]));
            std::fs::write(&path, encode(&image, 92).unwrap()).unwrap();
            path
        };
        let copy = sized(1800, 1350);
        let time = Value::Ascii(vec![b"2013:07:13 07:20:00".to_vec()]);
        with_exif(&copy, &[field(Tag::DateTimeOriginal, time)]);
        assert!(crate::exif::read_taken(&copy).is_some());
        let jpeg = for_model(&copy).unwrap();
        let small = dir.path().join("small.jpg");
        std::fs::write(&small, &jpeg).unwrap();
        assert!(exif_of(&small).is_none());
        let (image, profile) = decoded(&jpeg);
        assert_eq!(image.dimensions(), (896, 672));
        assert!(profile.is_none());
        assert!(close(image.get_pixel(400, 300).0, [200, 60, 60], 4));

        for (w, h, expected) in [
            (1350, 1800, (672, 896)),
            (3600, 2, (896, 1)),
            // Never enlarged.
            (400, 300, (400, 300)),
        ] {
            let jpeg = for_model(&sized(w, h)).unwrap();
            assert_eq!(decoded(&jpeg).0.dimensions(), expected);
        }
        assert!(for_model(&dir.path().join("missing.jpg")).is_err());
    }

    /// Grey, with fine stripes in the rows from `from` to `to`, in a column
    /// `wide` pixels wide.
    fn striped(from: u32, to: u32, wide: u32) -> GrayImage {
        GrayImage::from_fn(400, 300, |x, y| {
            let light = (from..to).contains(&y) && x < wide && x % 2 == 0;
            [if light { 250 } else { 120 }].into()
        })
    }

    #[test]
    fn a_wide_place_cuts_off_what_is_even() {
        // 229 of 300 rows are kept.
        let part = |image: &GrayImage| {
            let middle = middle(image) * 300.0;
            (middle - 114.5, middle + 114.5)
        };
        // Sky above, sky below, nothing to go by.
        assert!(part(&striped(80, 300, 400)).1 > 293.0);
        assert!(part(&striped(0, 200, 400)).0 < 1.0);
        assert!((part(&striped(0, 0, 0)).0 - 29.5).abs() < 5.0);
        // The narrow tip of a summit stays, and so does what is in between.
        assert!(part(&striped(16, 200, 8)).0 < 16.5);
        // An upright photo and a wide one are not trimmed.
        assert_eq!(middle(&GrayImage::new(300, 400)), 0.5);
        assert_eq!(middle(&GrayImage::new(400, 200)), 0.5);
        assert_eq!(middle(&GrayImage::new(1, 1)), 0.5);
    }

    /// Everything in one go: what is done, and what is said of the unreadable
    /// in the order of `photos`.
    fn copied_all(
        photos: &[Photo],
        dir: &Path,
        progress: &(dyn Fn(Stage, usize, usize) + Sync),
    ) -> (Done, Vec<String>) {
        std::fs::create_dir_all(dir).unwrap();
        let mut done = Done::default();
        let run = Run {
            progress,
            ..Run::to_the_end()
        };
        copy_all(photos, dir, &mut done, &run).unwrap();
        let bad = photos.iter().filter_map(|p| done.unreadable.get(&p.id));
        let bad = bad.cloned().collect();
        (done, bad)
    }

    #[test]
    fn a_broken_photo_is_reported_not_fatal() {
        needs_ffmpeg!();
        let dir = tempfile::tempdir().unwrap();
        let broken = dir.path().join("broken.jpg");
        std::fs::write(&broken, [0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3]).unwrap();
        let photos = [
            photo(filled(dir.path(), "a.jpg", "64x48", "red")),
            photo(broken),
            photo(filled(dir.path(), "b.png", "48x64", "blue")),
        ];
        let seen = Mutex::new(Vec::new());
        let copies = dir.path().join("copies");
        let (ok, bad) = copied_all(&photos, &copies, &|stage, done, total| {
            assert_eq!(stage, Stage::Photos);
            seen.lock().unwrap().push((done, total));
        });
        assert_eq!((ok.measured.len(), bad.len()), (2, 1));
        assert!(bad[0].starts_with("broken.jpg: "), "{}", bad[0]);
        let folder = dir.path().to_string_lossy();
        assert!(!bad[0].contains(folder.as_ref()), "{}", bad[0]);
        for good in [&photos[0], &photos[2]] {
            assert!(copies.join(format!("{}.jpg", good.id)).is_file());
            assert!(ok.measured.contains_key(&good.id));
        }
        // Nothing else, no rest of a failed one.
        assert_eq!(std::fs::read_dir(&copies).unwrap().count(), 2);
        assert_eq!(*seen.lock().unwrap(), [(1, 3), (2, 3), (3, 3)]);
    }

    /// The JPEG at `path` without the second half of its picture.
    fn halved(path: &Path) -> PathBuf {
        let bytes = std::fs::read(path).unwrap();
        let half = path.with_extension("half.jpg");
        std::fs::write(&half, &bytes[..bytes.len() / 2]).unwrap();
        half
    }

    #[test]
    fn a_photo_cut_in_half_is_named() {
        needs_ffmpeg!();
        let dir = tempfile::tempdir().unwrap();
        let whole = made(dir.path(), "a.jpg", "testsrc2=size=640x480");
        // One with a small picture in its data, which ends before the large one.
        let nested = made(dir.path(), "b.jpg", "testsrc2=size=640x480");
        let small = std::fs::read(filled(dir.path(), "c.jpg", "16x16", "red")).unwrap();
        with_segment(&nested, 0xE1, &small);
        let target = dir.path().join("target.jpg");
        for whole in [whole, nested] {
            assert!(copy_for_book(&whole, &target).is_ok());
            std::fs::remove_file(&target).unwrap();
            let half = halved(&whole);
            assert!(copy_for_book(&half, &target).is_err());
            assert!(!target.exists());
            let (ok, bad) = copied_all(&[photo(half)], &dir.path().join("copies"), &|_, _, _| {});
            assert!(ok.measured.is_empty());
            assert!(
                bad[0].ends_with(".half.jpg: it cannot be decoded"),
                "{bad:?}"
            );
        }
    }

    #[test]
    fn bytes_behind_the_picture_do_no_harm() {
        needs_ffmpeg!();
        let dir = tempfile::tempdir().unwrap();
        let source = made(dir.path(), "a.jpg", "testsrc2=size=640x480");
        let target = dir.path().join("target.jpg");
        let plain = copy_for_book(&source, &target).unwrap();
        // A film, as phones put it there, and a second picture that is cut.
        let mut with_video = std::fs::read(&source).unwrap();
        with_video.extend(b"\0\0\0\x18ftypmp42\0\0\0\0isommp42");
        with_video.extend([0xFF, 0xD8, 0xFF, 0xE0, 0x7F, 0xFF, 1, 2]);
        std::fs::write(&source, with_video).unwrap();
        assert_eq!(copy_for_book(&source, &target).unwrap(), plain);
    }

    #[test]
    fn a_jpeg_is_whole_if_its_picture_ends() {
        // A segment with an end in it, then a scan with a stuffed byte, a
        // restart and a filled marker.
        let start = [0xFF, 0xD8, 0xFF, 0xE1, 0, 4, 0xFF, 0xD9];
        let scan = [0xFF, 0xDA, 0, 2, 7, 0xFF, 0, 0xFF, 0xD0, 7];
        let jpeg = [&start[..], &scan, &[0xFF, 0xFF, 0xD9]].concat();
        assert!(is_whole(&jpeg));
        assert!(is_whole(&[&jpeg[..], &[1, 2, 3]].concat()));
        for end in 0..jpeg.len() {
            assert!(!is_whole(&jpeg[..end]), "{end}");
        }
        // The rest of the file was never written.
        assert!(!is_whole(&[&start[..], &scan, &[0; 64]].concat()));
    }

    #[test]
    fn a_file_of_another_kind_is_reported_by_its_name() {
        let dir = tempfile::tempdir().unwrap();
        let text = dir.path().join("notes.jpg");
        std::fs::write(&text, "no picture").unwrap();
        let missing = dir.path().join("gone.jpg");
        let (ok, bad) = copied_all(&[photo(text), photo(missing)], dir.path(), &|_, _, _| {});
        assert!(ok.measured.is_empty());
        let folder = dir.path().to_string_lossy();
        assert!(bad[0].starts_with("notes.jpg: "), "{}", bad[0]);
        assert!(bad[1].starts_with("gone.jpg: "), "{}", bad[1]);
        assert!(bad.iter().all(|b| !b.contains(folder.as_ref())), "{bad:?}");
    }

    #[test]
    fn a_part_beyond_the_photo_shows_it_as_in_a_mirror() {
        let dir = tempfile::tempdir().unwrap();
        let copy = dir.path().join("a.jpg");
        // Lighter to the right, by 2 a pixel.
        let image = RgbImage::from_fn(100, 60, |x, _| [2 * x as u8; 3].into());
        std::fs::write(&copy, encode(&image, 100).unwrap()).unwrap();
        let shown = |part: [i64; 4]| {
            let [_, _, w, h] = part.map(|side| side as f32);
            // 254 dpi: ten pixels on a millimetre.
            let jpeg = cut_part(&copy, (100, 60), part, (w / 10.0, h / 10.0), 254.0).unwrap();
            decode(&jpeg).unwrap().0
        };
        let near = |image: &RgbImage, x: u32, expected: i32| {
            let found = i32::from(image.get_pixel(x, 5).0[0]);
            assert!((found - expected).abs() <= 4, "{x}: {found} {expected}");
        };
        let within = shown([20, 10, 30, 20]);
        assert_eq!(within.dimensions(), (30, 20));
        near(&within, 0, 40);
        near(&within, 29, 98);
        let beyond = shown([-10, -5, 120, 70]);
        assert_eq!(beyond.dimensions(), (120, 70));
        for (x, expected) in [(0, 18), (9, 0), (10, 0), (109, 198), (119, 180)] {
            near(&beyond, x, expected);
        }
        for part in [[0, 0, 0, 10], [0, 0, 10, -1], [0, 0, 1 << 40, 10]] {
            assert!(cut_part(&copy, (100, 60), part, (10.0, 10.0), 254.0).is_err());
        }
    }
}
