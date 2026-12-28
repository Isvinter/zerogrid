//! Whether a photo file is there to its end, or only half copied. ffmpeg makes a
//! picture of half a file too.

use std::fs::File;
use std::io::{BufRead, BufReader, Read, Result, Seek, SeekFrom};
use std::path::Path;

use picture_tools::Format;

/// `false` if the end is missing; what stands behind the picture is no matter.
pub(super) fn is_whole(path: &Path, format: Format) -> Result<bool> {
    let file = File::open(path)?;
    let len = file.metadata()?.len();
    let mut file = BufReader::with_capacity(1 << 16, file);
    let whole = match format {
        Format::Jpeg => jpeg(&mut file),
        Format::Png => png(&mut file, len),
        Format::Webp => webp(&mut file, len),
        Format::Heif => heif(&mut file, len),
    };
    match whole {
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => Ok(false),
        whole => whole,
    }
}

fn take<const N: usize>(file: &mut impl Read) -> Result<[u8; N]> {
    let mut bytes = [0; N];
    file.read_exact(&mut bytes)?;
    Ok(bytes)
}

/// Goes from marker to marker, so that the end of a small picture in the EXIF
/// data is not taken for that of the photo.
fn jpeg(file: &mut BufReader<File>) -> Result<bool> {
    file.seek(SeekFrom::Start(2))?;
    loop {
        // To the next 0xFF: through the picture itself, or from a segment to the next.
        let buffer = file.fill_buf()?;
        if buffer.is_empty() {
            return Ok(false);
        }
        let Some(at) = buffer.iter().position(|&byte| byte == 0xFF) else {
            let all = buffer.len();
            file.consume(all);
            continue;
        };
        file.consume(at + 1);
        let [mut marker] = take(file)?;
        while marker == 0xFF {
            [marker] = take(file)?;
        }
        match marker {
            0xD9 => return Ok(true),
            // Within the picture: a plain 0xFF, and marks to start again at.
            0x00 | 0x01 | 0xD0..=0xD8 => {}
            _ => {
                let length = u16::from_be_bytes(take(file)?);
                file.seek_relative(i64::from(length.saturating_sub(2)))?;
            }
        }
    }
}

fn png(file: &mut BufReader<File>, len: u64) -> Result<bool> {
    let mut at = 8;
    loop {
        file.seek(SeekFrom::Start(at))?;
        let size = u32::from_be_bytes(take(file)?);
        let kind: [u8; 4] = take(file)?;
        // Size and kind before the data, a checksum behind them.
        at += u64::from(size) + 12;
        if at > len {
            return Ok(false);
        }
        if &kind == b"IEND" {
            return Ok(true);
        }
    }
}

fn webp(file: &mut BufReader<File>, len: u64) -> Result<bool> {
    file.seek(SeekFrom::Start(4))?;
    Ok(u64::from(u32::from_le_bytes(take(file)?)) + 8 <= len)
}

/// The boxes with the description and with the picture data must be complete.
fn heif(file: &mut BufReader<File>, len: u64) -> Result<bool> {
    let (mut at, mut described, mut data) = (0, false, false);
    while at < len && !(described && data) {
        file.seek(SeekFrom::Start(at))?;
        let size = u32::from_be_bytes(take(file)?);
        let kind: [u8; 4] = take(file)?;
        let size = match size {
            0 => len - at,
            1 => u64::from_be_bytes(take(file)?),
            size => u64::from(size),
        };
        let end = at.checked_add(size);
        let Some(end) = end.filter(|end| size >= 8 && *end <= len) else {
            return Ok(false);
        };
        described |= &kind == b"meta";
        data |= &kind == b"mdat";
        at = end;
    }
    // A small picture may stand in the description itself.
    Ok(described)
}
