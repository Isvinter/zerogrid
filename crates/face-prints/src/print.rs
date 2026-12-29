//! The print of a face, and AuraFace, which makes it.

use std::fmt;

use image::RgbImage;
use tract_onnx::pb::ModelProto;
use tract_onnx::prelude::*;

use crate::ModelError;
use crate::align::SIDE;

/// How many numbers a print has.
pub const DIM: usize = 512;

const SCALE: f32 = 32767.0;

/// What makes a face alike to others of the same person: a direction, so its
/// length is 1.
#[derive(Clone)]
pub struct Print([f32; DIM]);

impl Print {
    /// `values` brought to length 1; `None` if they have no direction.
    pub(crate) fn of(values: &[f32]) -> Option<Print> {
        let values: &[f32; DIM] = values.try_into().ok()?;
        let length = length(values);
        (length.is_finite() && length > 0.0)
            .then(|| Print(values.map(|v| (f64::from(v) / length) as f32)))
    }

    /// 1: the same, about 0: somebody else.
    pub fn likeness(&self, other: &Print) -> f32 {
        // Eight sums side by side, so that the processor takes eight at a time.
        let mut sums = [0.0; 8];
        for (a, b) in self
            .0
            .as_chunks::<8>()
            .0
            .iter()
            .zip(other.0.as_chunks::<8>().0)
        {
            for ((sum, a), b) in sums.iter_mut().zip(a).zip(b) {
                *sum += a * b;
            }
        }
        sums.iter().sum()
    }

    /// 1024 bytes: every number times 32767, as a little-endian `i16`.
    pub fn to_bytes(&self) -> Vec<u8> {
        let number = |v: &f32| ((v * SCALE).round() as i16).to_le_bytes();
        self.0.iter().flat_map(number).collect()
    }

    /// `None` if these are not the bytes of a print.
    pub fn from_bytes(bytes: &[u8]) -> Option<Print> {
        let mut values = [0.0; DIM];
        if bytes.len() != 2 * DIM {
            return None;
        }
        for (value, bytes) in values.iter_mut().zip(bytes.as_chunks().0) {
            *value = f32::from(i16::from_le_bytes(*bytes)) / SCALE;
        }
        // Rounding changes the length by less than a thousandth.
        if (length(&values) - 1.0).abs() > 0.001 {
            return None;
        }
        Print::of(&values)
    }
}

fn length(values: &[f32; DIM]) -> f64 {
    values
        .iter()
        .map(|v| f64::from(*v).powi(2))
        .sum::<f64>()
        .sqrt()
}

/// Without the numbers, which are private.
impl fmt::Debug for Print {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("Print(..)")
    }
}

/// AuraFace.
pub(crate) struct Printer(Arc<TypedRunnableModel>);

impl Printer {
    pub(crate) fn new(network: ModelProto) -> TractResult<Printer> {
        let mut layers = tract_onnx::onnx().model_for_proto_model(&network)?;
        // It is as large as the file.
        drop(network);
        let side = SIDE as usize;
        layers.set_input_fact(0, f32::fact([1, 3, side, side]).into())?;
        Ok(Printer(layers.into_optimized()?.into_runnable()?))
    }

    /// `face`: as `align::cut` gives it.
    pub(crate) fn print(&self, face: &RgbImage) -> Result<Print, ModelError> {
        let output = self
            .0
            .run(tvec!(input_of(face).into()))
            .map_err(|_| ModelError::Failed)?;
        let values = output
            .first()
            .and_then(|v| v.as_plain_ram()?.as_slice::<f32>().ok());
        values.and_then(Print::of).ok_or(ModelError::Failed)
    }
}

/// Red, green, blue one after the other, from -1 to 1.
fn input_of(face: &RgbImage) -> Tensor {
    let shape = (1, 3, face.height() as usize, face.width() as usize);
    tract_ndarray::Array4::from_shape_fn(shape, |(_, colour, y, x)| {
        (f32::from(face.get_pixel(x as u32, y as u32).0[colour]) - 127.5) / 127.5
    })
    .into()
}

#[cfg(test)]
mod tests {
    use image::Rgb;

    use super::*;

    /// Invented numbers that are always the same for the same `seed`.
    fn invented(seed: u64) -> Print {
        let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        let values: Vec<f32> = (0..DIM)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                (state >> 40) as f32 / (1 << 23) as f32 - 1.0
            })
            .collect();
        Print::of(&values).unwrap()
    }

    #[test]
    fn a_print_has_length_1() {
        for seed in 1..20 {
            let print = invented(seed);
            assert!((print.likeness(&print) - 1.0).abs() < 1e-5);
            assert!(print.likeness(&invented(seed + 1)).abs() < 0.3);
        }
    }

    #[test]
    fn likeness_is_the_product_of_all_numbers() {
        let one_at = |at: usize| {
            let mut values = [0.0; DIM];
            values[at] = 5.0;
            Print::of(&values).unwrap()
        };
        for at in 0..DIM {
            assert_eq!(one_at(at).likeness(&one_at(at)), 1.0);
            assert_eq!(one_at(at).likeness(&one_at((at + 1) % DIM)), 0.0);
        }
    }

    #[test]
    fn a_print_survives_its_bytes() {
        for seed in 1..20 {
            let print = invented(seed);
            let bytes = print.to_bytes();
            assert_eq!(bytes.len(), 1024);
            let back = Print::from_bytes(&bytes).unwrap();
            assert!(print.likeness(&back) >= 0.9999);
            assert_eq!(back.to_bytes(), bytes);
        }
    }

    #[test]
    fn the_bytes_are_as_agreed() {
        let mut values = [0.0; DIM];
        values[0] = -0.6;
        values[511] = 0.8;
        let bytes = Print::of(&values).unwrap().to_bytes();
        assert_eq!(bytes[..2], (-19660_i16).to_le_bytes());
        assert_eq!(bytes[1022..], 26214_i16.to_le_bytes());
        assert!(bytes[2..1022].iter().all(|b| *b == 0));
    }

    #[test]
    fn other_bytes_are_no_print() {
        let good = invented(1).to_bytes();
        assert!(Print::from_bytes(&[]).is_none());
        assert!(Print::from_bytes(&good[..1023]).is_none());
        assert!(Print::from_bytes(&[&good[..], &[0, 0]].concat()).is_none());
        // Not of length 1.
        assert!(Print::from_bytes(&[0; 1024]).is_none());
        assert!(Print::from_bytes(&[0x7F; 1024]).is_none());
    }

    #[test]
    fn numbers_without_a_direction_are_no_print() {
        assert!(Print::of(&[0.0; DIM]).is_none());
        assert!(Print::of(&[f32::NAN; DIM]).is_none());
        assert!(Print::of(&[f32::MAX; DIM]).is_some_and(|p| (p.likeness(&p) - 1.0).abs() < 1e-5));
        assert!(Print::of(&[1.0; DIM - 1]).is_none());
    }

    #[test]
    fn debug_shows_no_numbers() {
        assert_eq!(format!("{:?}", invented(1)), "Print(..)");
    }

    #[test]
    fn auraface_gets_red_first_from_minus_1_to_1() {
        let mut face = RgbImage::from_pixel(SIDE, SIDE, Rgb([255, 0, 51]));
        face.put_pixel(3, 1, Rgb([0, 255, 0]));
        let input = input_of(&face);
        let input = input.to_plain_array_view::<f32>().unwrap();
        assert_eq!(input.shape(), [1, 3, 112, 112]);
        assert_eq!([0, 1, 2].map(|c| input[[0, c, 0, 0]]), [1.0, -1.0, -0.6]);
        assert_eq!([0, 1, 2].map(|c| input[[0, c, 1, 3]]), [-1.0, 1.0, -1.0]);
        assert_eq!(input[[0, 0, 3, 1]], 1.0);
    }
}
