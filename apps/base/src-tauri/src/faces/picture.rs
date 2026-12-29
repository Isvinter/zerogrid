//! A photo as the search looks at it, and the small pictures of the faces on it.

use std::path::Path;
use std::process::Command;

use face_prints::Area;
use image::RgbImage;
use image::codecs::jpeg::JpegEncoder;
use image::imageops::{self, FilterType};
use picture_tools::{Failed, Format, TOOLS, run_while, upright_while};

/// The longest side the search gets; the limits of the prints were measured with it.
const SIDE: u32 = 2400;
/// Never larger than the photo is. By area, as the pictures were made then.
const SMALLER: &str = r"scale=w=min(2400\,iw):h=min(2400\,ih):force_original_aspect_ratio=decrease:flags=area+accurate_rnd+full_chroma_int,setsar=1";
/// The longest side of the small picture of a face.
const FACE_SIDE: u32 = 160;
/// How much larger than the face its picture is.
const WITH_MARGIN: f32 = 1.5;
const QUALITY: u8 = 85;

/// The photo, upright. `go_on` is asked all the time, so that it can be given up.
pub fn read(photo: &Path, go_on: &dyn Fn() -> bool) -> Result<RgbImage, Failed> {
    let format = Format::of(photo).ok_or("no picture")?;
    let made = upright_while(photo, format, Some(SMALLER), true, TOOLS, go_on)?;
    let mut command = on_one_thread(&made);
    command.args(["-pix_fmt", "rgb24", "-c:v", "ppm", "-f", "image2pipe", "-"]);
    let picture = run_while(&mut command, TOOLS.limit, go_on)?;
    let picture = from_ppm(picture).ok_or("no whole picture")?;
    let (width, height) = picture.dimensions();
    if width.min(height) == 0 || width.max(height) > SIDE {
        return Err("a picture of a strange shape".into());
    }
    Ok(picture)
}

/// Several photos are read side by side, each with one thread. Options in front of
/// the file are for reading it.
fn on_one_thread(ffmpeg: &Command) -> Command {
    let mut command = Command::new(ffmpeg.get_program());
    command.args(["-filter_threads", "1", "-filter_complex_threads", "1"]);
    command.args(["-threads", "1"]).args(ffmpeg.get_args());
    command
}

/// `P6`, width, height and 255, each with one space behind it, then the pixels.
fn from_ppm(mut file: Vec<u8>) -> Option<RgbImage> {
    let mut parts = file.splitn(5, u8::is_ascii_whitespace);
    let mut next = || std::str::from_utf8(parts.next()?).ok();
    if next()? != "P6" {
        return None;
    }
    let (width, height) = (next()?.parse().ok()?, next()?.parse().ok()?);
    if next()? != "255" {
        return None;
    }
    let pixels = parts.next()?.len();
    file.drain(..file.len() - pixels);
    RgbImage::from_raw(width, height, file)
}

/// The face with some margin, as a JPEG of at most 160 pixels: square unless the
/// photo is too narrow for that, and never larger than it is on the photo. Empty
/// if it cannot be made.
pub fn of_face(photo: &RgbImage, area: Area) -> Vec<u8> {
    let (width, height) = photo.dimensions();
    let (w, h) = (area.w * width as f32, area.h * height as f32);
    let side = (w.max(h) * WITH_MARGIN).round().max(1.0) as u32;
    // Moved into the photo where it would reach over the edge.
    let place = |from: f32, length: f32, all: u32| {
        let side = side.min(all);
        let start = from * all as f32 + length / 2.0 - side as f32 / 2.0;
        // Also what is no number becomes 0.
        ((start.max(0.0) as u32).min(all - side), side)
    };
    let ((x, w), (y, h)) = (place(area.x, w, width), place(area.y, h, height));
    let cut = imageops::crop_imm(photo, x, y, w, h).to_image();
    let longest = w.max(h);
    let small = match longest > FACE_SIDE {
        true => {
            let fit = |side: u32| (side * FACE_SIDE / longest).max(1);
            imageops::resize(&cut, fit(w), fit(h), FilterType::Triangle)
        }
        false => cut,
    };
    let mut jpeg = Vec::new();
    match JpegEncoder::new_with_quality(&mut jpeg, QUALITY).encode_image(&small) {
        Ok(()) => jpeg,
        Err(_) => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use image::Rgb;

    use super::*;
    use crate::media::ffmpeg_available;
    use crate::pictures::tests::with_exif;

    const RED: Rgb<u8> = Rgb([200, 30, 30]);
    const BLUE: Rgb<u8> = Rgb([30, 30, 200]);

    /// Red on the left, blue on the right.
    fn drawn(width: u32, height: u32) -> RgbImage {
        RgbImage::from_fn(width, height, |x, _| match x < width / 2 {
            true => RED,
            false => BLUE,
        })
    }

    fn saved(dir: &tempfile::TempDir, picture: &RgbImage) -> PathBuf {
        let path = dir.path().join("photo.jpg");
        picture.save(&path).unwrap();
        path
    }

    fn is_like(a: &Rgb<u8>, b: &Rgb<u8>) -> bool {
        a.0.iter().zip(b.0).all(|(a, b)| a.abs_diff(b) < 12)
    }

    macro_rules! needs_ffmpeg {
        () => {
            if !ffmpeg_available() {
                eprintln!("skipped: ffmpeg is not installed");
                return;
            }
        };
    }

    #[test]
    fn a_photo_is_made_smaller_but_never_larger() {
        needs_ffmpeg!();
        let dir = tempfile::tempdir().unwrap();
        for (from, to) in [
            ((3000, 2000), (2400, 1600)),
            ((1000, 3000), (800, 2400)),
            ((301, 201), (301, 201)),
        ] {
            let photo = saved(&dir, &drawn(from.0, from.1));
            let read = read(&photo, &|| true).unwrap();
            assert_eq!(read.dimensions(), to);
            assert!(is_like(read.get_pixel(5, 5), &RED));
            assert!(is_like(read.get_pixel(to.0 - 5, to.1 - 5), &BLUE));
        }
    }

    #[test]
    fn a_photo_is_turned_upright() {
        needs_ffmpeg!();
        let dir = tempfile::tempdir().unwrap();
        let photo = saved(&dir, &drawn(300, 200));
        with_exif(&photo, 6);
        // Turned clockwise: what was on the left is above.
        let read = read(&photo, &|| true).unwrap();
        assert_eq!(read.dimensions(), (200, 300));
        assert!(is_like(read.get_pixel(100, 5), &RED));
        assert!(is_like(read.get_pixel(100, 295), &BLUE));
    }

    #[test]
    fn a_heic_photo_of_tiles_is_read() {
        needs_ffmpeg!();
        let heic = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/heic/tiled.heic");
        assert!(read(&heic, &|| true).is_ok());
    }

    #[test]
    fn what_is_no_picture_is_told_from_a_stop() {
        needs_ffmpeg!();
        let dir = tempfile::tempdir().unwrap();
        let photo = saved(&dir, &drawn(300, 200));
        assert!(matches!(read(&photo, &|| false), Err(Failed::Stopped(_))));
        std::fs::write(&photo, [0xFF, 0xD8, 0xFF, 0]).unwrap();
        assert!(matches!(read(&photo, &|| true), Err(Failed::Picture(_))));
        std::fs::write(&photo, "text").unwrap();
        assert!(matches!(read(&photo, &|| true), Err(Failed::Picture(_))));
    }

    #[test]
    fn only_whole_pixels_are_taken() {
        let ppm = |text: &str, pixels: usize| {
            let mut file = text.as_bytes().to_vec();
            // Also where the pixels look like spaces.
            file.extend(vec![b' '; pixels]);
            from_ppm(file).map(|picture| picture.dimensions())
        };
        assert_eq!(ppm("P6\n2 3\n255\n", 18), Some((2, 3)));
        assert_eq!(ppm("P6\n2 3\n255\n", 17), None);
        assert_eq!(ppm("P6\n2 3\n65535\n", 36), None);
        assert_eq!(ppm("P5\n2 3\n255\n", 18), None);
        assert_eq!(ppm("", 0), None);
    }

    fn small(photo: &RgbImage, [x, y, w, h]: [f32; 4]) -> RgbImage {
        let jpeg = of_face(photo, Area { x, y, w, h });
        image::load_from_memory(&jpeg).unwrap().to_rgb8()
    }

    #[test]
    fn a_face_has_some_margin() {
        // A red face from 400 to 600 on blue.
        let is_face = |x: u32, y: u32| (400..600).contains(&x) && (400..600).contains(&y);
        let photo = RgbImage::from_fn(1000, 1000, |x, y| match is_face(x, y) {
            true => RED,
            false => BLUE,
        });
        let small = small(&photo, [0.4, 0.4, 0.2, 0.2]);
        assert_eq!(small.dimensions(), (160, 160));
        // A sixth of the picture on each side.
        assert!(is_like(small.get_pixel(18, 80), &BLUE));
        assert!(is_like(small.get_pixel(36, 80), &RED));
        assert!(is_like(small.get_pixel(142, 80), &BLUE));
    }

    #[test]
    fn a_face_at_the_edge_stays_on_the_photo() {
        let photo = drawn(400, 200);
        // As rounding may give them, over the edge by a trace.
        for (area, size) in [
            ([0.0, 0.0, 0.1, 0.2], (60, 60)),
            ([0.900_000_04, 0.8, 0.1, 0.2], (60, 60)),
            ([0.0, 0.0, 1.000_000_1, 1.0], (160, 80)),
            ([1.0, 1.0, 0.0, 0.0], (1, 1)),
            ([f32::NAN; 4], (1, 1)),
        ] {
            assert_eq!(small(&photo, area).dimensions(), size, "{area:?}");
        }
        let right = small(&photo, [0.9, 0.8, 0.1, 0.2]);
        assert!(is_like(right.get_pixel(59, 59), &BLUE));
    }
}
