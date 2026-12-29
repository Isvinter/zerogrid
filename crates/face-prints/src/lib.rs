//! Finds the faces on a photo and makes a print of each: a row of numbers that
//! is alike for photos of the same person. Two networks do it, both on the
//! processor: YuNet, which comes with the crate, and AuraFace, whose file Base
//! loads when the user wants it.
//!
//! Faces and prints are as private as the photos: no error and no `Debug` here
//! shows anything of them.

mod align;
mod find;
mod print;

use std::fs::File;
use std::io::{self, Read, Seek};
use std::path::Path;

use image::RgbImage;
use sha2::{Digest, Sha256};
use thiserror::Error;

pub use print::{DIM, Print};

use find::{Finder, Found};
use print::Printer;

/// `glintr100.onnx` of `fal/AuraFace-v1` at af6d057c9b0ec4071d4c49c80e3539258798b609.
const AURAFACE_SHA256: [u8; 32] = [
    0xa7, 0x93, 0x3e, 0xa5, 0x33, 0x01, 0x13, 0xb0, 0x1c, 0x9b, 0x60, 0x35, 0x1d, 0x8f, 0x4c, 0x33,
    0x00, 0x3f, 0x14, 0x5d, 0x84, 0x70, 0xac, 0x5f, 0x0e, 0x52, 0xee, 0x2e, 0xff, 0xe2, 0x5c, 0x60,
];

/// Smaller faces say too little about who it is.
const LEAST_WIDTH: f32 = 40.0;

/// Without paths and texts: those of the networks' runner may say anything.
#[derive(Debug, Error, Clone, Copy, PartialEq, Eq)]
pub enum ModelError {
    #[error("the model file cannot be read: {0:?}")]
    Unreadable(io::ErrorKind),
    #[error("the model file is not the one it should be")]
    Broken,
    /// Both networks are known to work, so this is an error of the program or
    /// a lack of memory.
    #[error("a network did not run")]
    Failed,
}

impl From<io::Error> for ModelError {
    fn from(error: io::Error) -> Self {
        ModelError::Unreadable(error.kind())
    }
}

/// Where a face is: fractions 0..=1 of the upright photo, cut off at its edges.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Area {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[derive(Debug, Clone)]
pub struct Face {
    pub area: Area,
    /// In pixels of the photo given, what lies outside of it included; at least 40.
    pub width_px: u32,
    /// How sure it is that this is a face, 0.6..=1.
    pub score: f32,
    pub print: Print,
}

/// Something that finds faces; tests of others play it.
pub trait FaceFinder: Send + Sync {
    fn faces(&self, photo: &RgbImage) -> Result<Vec<Face>, ModelError>;
}

/// Both networks. Any number of threads may use one at the same time.
pub struct Model {
    finder: Finder,
    printer: Printer,
}

impl Model {
    /// Takes seconds. `Broken` unless the file is exactly the known one.
    pub fn open(auraface: &Path) -> Result<Model, ModelError> {
        let mut file = File::open(auraface)?;
        // First through the whole file without keeping it: it is large.
        let mut sum = Sha256::new();
        let mut part = vec![0; 1 << 20];
        loop {
            match file.read(&mut part)? {
                0 => break,
                read => sum.update(&part[..read]),
            }
        }
        if sum.finalize()[..] != AURAFACE_SHA256 {
            return Err(ModelError::Broken);
        }
        file.rewind()?;
        let printer = Printer::read(&mut file).map_err(|_| ModelError::Failed)?;
        let finder = Finder::new().map_err(|_| ModelError::Failed)?;
        Ok(Model { finder, printer })
    }

    /// `photo`: upright, longer side at most 2400. The surest face comes first.
    pub fn faces(&self, photo: &RgbImage) -> Result<Vec<Face>, ModelError> {
        let mut faces = Vec::new();
        for found in self.finder.find(photo)? {
            let Some((area, width_px)) = place(&found, photo.dimensions()) else {
                continue;
            };
            let Some(cut) = align::cut(photo, &found.points) else {
                continue;
            };
            let print = self.printer.print(&cut)?;
            faces.push(Face {
                area,
                width_px,
                score: found.score,
                print,
            });
        }
        Ok(faces)
    }
}

impl FaceFinder for Model {
    fn faces(&self, photo: &RgbImage) -> Result<Vec<Face>, ModelError> {
        Model::faces(self, photo)
    }
}

/// The area and width of a face, `None` if it is too small or not on the photo.
fn place(found: &Found, (width, height): (u32, u32)) -> Option<(Area, u32)> {
    if found.w < LEAST_WIDTH {
        return None;
    }
    let cut = |from: f32, length: f32, side: u32| {
        let side = side as f32;
        let (start, end) = (from.clamp(0.0, side), (from + length).clamp(0.0, side));
        (start / side, (end - start) / side)
    };
    let ((x, w), (y, h)) = (cut(found.x, found.w, width), cut(found.y, found.h, height));
    (w > 0.0 && h > 0.0).then_some((Area { x, y, w, h }, found.w as u32))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(x: f32, y: f32, w: f32, h: f32) -> Found {
        Found {
            x,
            y,
            w,
            h,
            score: 0.9,
            points: [[0.0; 2]; 5],
        }
    }

    #[test]
    fn a_file_with_other_content_is_broken() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("model.onnx");
        for content in [&b""[..], b"not a network", find::YUNET] {
            std::fs::write(&path, content).unwrap();
            assert_eq!(Model::open(&path).err(), Some(ModelError::Broken));
        }
    }

    #[test]
    fn a_missing_file_is_told_from_a_broken_one() {
        let dir = tempfile::tempdir().unwrap();
        let error = Model::open(&dir.path().join("secret-name")).err().unwrap();
        assert_eq!(error, ModelError::Unreadable(io::ErrorKind::NotFound));
        assert!(!format!("{error} {error:?}").contains("secret"));
    }

    #[test]
    fn a_model_can_be_shared_between_threads() {
        fn shared<T: FaceFinder + Send + Sync + 'static>() {}
        shared::<Model>();
    }

    #[test]
    fn a_place_is_a_fraction_of_the_photo() {
        let (area, width) = place(&found(100.0, 50.0, 80.0, 100.0), (400, 200)).unwrap();
        assert_eq!(
            area,
            Area {
                x: 0.25,
                y: 0.25,
                w: 0.2,
                h: 0.5
            }
        );
        assert_eq!(width, 80);
    }

    #[test]
    fn a_face_over_the_edge_is_cut_off_but_keeps_its_width() {
        let (area, width) = place(&found(-20.0, 150.0, 80.0, 100.0), (400, 200)).unwrap();
        assert_eq!(
            area,
            Area {
                x: 0.0,
                y: 0.75,
                w: 0.15,
                h: 0.25
            }
        );
        assert_eq!(width, 80);
        assert!(place(&found(400.0, 0.0, 80.0, 100.0), (400, 200)).is_none());
        assert!(place(&found(0.0, -100.0, 80.0, 100.0), (400, 200)).is_none());
    }

    #[test]
    fn faces_below_40_pixels_are_left_out() {
        assert!(place(&found(0.0, 0.0, 39.9, 50.0), (400, 200)).is_none());
        assert_eq!(
            place(&found(0.0, 0.0, 40.0, 50.0), (400, 200)).unwrap().1,
            40
        );
    }
}
