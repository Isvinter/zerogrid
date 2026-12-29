//! Finds the faces on a photo and makes a print of each: a row of numbers that
//! is alike for photos of the same person. Two networks do it, both on the
//! processor: YuNet, which comes with the crate, and AuraFace, whose file Base
//! loads when the user wants it.
//!
//! Faces and prints are as private as the photos: no error and no `Debug` here
//! shows anything of them. The crate has no logger; if one is ever added, `tract`
//! must stay below the level trace, where it writes out the numbers it works on.

mod align;
mod find;
mod print;
mod trim;

use std::fmt;
use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

use image::RgbImage;
use sha2::{Digest, Sha256};
use thiserror::Error;
use tract_onnx::pb::ModelProto;
use tract_onnx::prelude::Framework;

pub use print::{DIM, Print};

use find::{Finder, Found};
use print::Printer;
use trim::{TrimOnDrop, trim};

/// `glintr100.onnx` of `fal/AuraFace-v1` at af6d057c9b0ec4071d4c49c80e3539258798b609.
pub const AURAFACE_SHA256: [u8; 32] = [
    0xa7, 0x93, 0x3e, 0xa5, 0x33, 0x01, 0x13, 0xb0, 0x1c, 0x9b, 0x60, 0x35, 0x1d, 0x8f, 0x4c, 0x33,
    0x00, 0x3f, 0x14, 0x5d, 0x84, 0x70, 0xac, 0x5f, 0x0e, 0x52, 0xee, 0x2e, 0xff, 0xe2, 0x5c, 0x60,
];

/// The size of that file.
pub const AURAFACE_BYTES: u64 = 260_694_151;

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
/// By rounding, `x + w` and `y + h` may exceed 1 by a trace.
#[derive(Clone, Copy, PartialEq)]
pub struct Area {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// Without the numbers, which are private.
impl fmt::Debug for Area {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("Area(..)")
    }
}

#[derive(Clone)]
pub struct Face {
    pub area: Area,
    /// In pixels of the photo given, what lies outside of it included; at least 40.
    pub width_px: u32,
    /// How sure it is that this is a face, 0.6..=1.
    pub score: f32,
    pub print: Print,
}

/// Without place, size and print, which are private.
impl fmt::Debug for Face {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("Face(..)")
    }
}

/// Something that finds faces; tests of others play it.
pub trait FaceFinder: Send + Sync {
    fn faces(&self, photo: &RgbImage) -> Result<Vec<Face>, ModelError>;
}

/// Both networks. Any number of threads may use one at the same time.
pub struct Model {
    finder: Finder,
    printer: Printer,
    /// Must stay the last field: they are dropped in this order.
    _trim: TrimOnDrop,
}

impl Model {
    /// Takes seconds. `Broken` unless the file is exactly the known one.
    pub fn open(auraface: &Path) -> Result<Model, ModelError> {
        // Before anything else, so that it goes last also if this fails.
        let trim_on_drop = TrimOnDrop;
        let file = File::open(auraface)?;
        // Another file is not even read: it may be of any size.
        if file.metadata()?.len() != AURAFACE_BYTES {
            return Err(ModelError::Broken);
        }
        let network = read_network(&mut file.take(AURAFACE_BYTES), &AURAFACE_SHA256)?;
        let printer = Printer::new(network).map_err(|_| ModelError::Failed)?;
        let finder = Finder::new().map_err(|_| ModelError::Failed)?;
        // What was needed only for preparing would stay as long as the model.
        trim();
        Ok(Model {
            finder,
            printer,
            _trim: trim_on_drop,
        })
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

/// Reads a file and computes its SHA-256 on the way.
struct Hashing<'a> {
    file: &'a mut dyn Read,
    sum: Sha256,
    failed: Option<io::ErrorKind>,
}

impl Read for Hashing<'_> {
    fn read(&mut self, part: &mut [u8]) -> io::Result<usize> {
        match self.file.read(part) {
            Ok(read) => {
                self.sum.update(&part[..read]);
                Ok(read)
            }
            Err(error) => {
                // One that only asks to try again is not the end.
                if error.kind() != io::ErrorKind::Interrupted {
                    self.failed = Some(error.kind());
                }
                Err(error)
            }
        }
    }
}

/// The network in a file; `Broken` unless exactly the bytes read have this
/// SHA-256.
fn read_network(file: &mut dyn Read, sha256: &[u8; 32]) -> Result<ModelProto, ModelError> {
    let sum = Sha256::new();
    let mut file = Hashing {
        file,
        sum,
        failed: None,
    };
    // Reads to the end before it looks at anything.
    let network = tract_onnx::onnx().proto_model_for_read(&mut file);
    if let Some(kind) = file.failed {
        return Err(ModelError::Unreadable(kind));
    }
    if file.sum.finalize()[..] != sha256[..] {
        return Err(ModelError::Broken);
    }
    network.map_err(|_| ModelError::Failed)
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
    fn a_network_with_one_other_byte_is_broken() {
        let known: [u8; 32] = Sha256::digest(find::YUNET).into();
        let read = |bytes: &[u8]| read_network(&mut &bytes[..], &known).map(|_| ());
        assert_eq!(read(find::YUNET), Ok(()));
        let mut other = find::YUNET.to_vec();
        // A weight, so that it is still a network that can be read.
        other[150_000] ^= 1;
        assert_eq!(read(&other), Err(ModelError::Broken));
        assert_eq!(read(&find::YUNET[..200_000]), Err(ModelError::Broken));
    }

    #[test]
    fn a_disk_that_fails_is_told_from_a_broken_file() {
        struct Failing;
        impl Read for Failing {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                Err(io::ErrorKind::PermissionDenied.into())
            }
        }
        let known: [u8; 32] = Sha256::digest(find::YUNET).into();
        let mut half = find::YUNET[..1000].chain(Failing);
        let error = read_network(&mut half, &known).map(|_| ());
        assert_eq!(
            error,
            Err(ModelError::Unreadable(io::ErrorKind::PermissionDenied))
        );
    }

    #[test]
    fn debug_shows_nothing_of_a_face() {
        let (area, width_px) = place(&found(100.0, 50.0, 80.0, 100.0), (400, 200)).unwrap();
        let mut values = [0.0; DIM];
        values[0] = 1.0;
        let print = Print::of(&values).unwrap();
        let face = Face {
            area,
            width_px,
            score: 0.9,
            print,
        };
        assert_eq!(format!("{area:?} {face:?}"), "Area(..) Face(..)");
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
