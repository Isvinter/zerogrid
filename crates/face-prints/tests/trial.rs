//! Compares with the trial that the limits of Base were measured with. It used
//! OpenCV and ONNX Runtime on private photos, so neither these nor what it
//! found are in the repository, and this test prints numbers only. It needs
//! `--release`.
//!
//! `ZEROGRID_FACE_PROBE`: the folder of the trial with `test/<number>.jpg`
//! (three digits) and `models/auraface.onnx`. `ZEROGRID_FACE_PROBE_FACES`: a
//! file made of its `faces.pkl`, one record of 2072 bytes for each face in `T`,
//! all of it little-endian: the number of the photo (u32); x, y, width and height of
//! `box` in pixels and `score` (5 × f32); `aura` (512 × f32). In Python:
//!
//! ```python
//! for number, faces in T.items():
//!     for f in faces:
//!         out.write(struct.pack("<I5f512f", number, *f["box"], f["score"], *f["aura"]))
//! ```

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use face_prints::{DIM, Face, Model, Print};
use image::RgbImage;

struct Known {
    /// Left, top, right, bottom in pixels, cut off at the edges of the photo.
    area: [f32; 4],
    width: f32,
    print: Print,
}

fn folder() -> PathBuf {
    std::env::var_os("ZEROGRID_FACE_PROBE")
        .expect("the folder of the trial")
        .into()
}

fn known() -> Vec<(u32, [f32; 4], Print)> {
    let path = std::env::var_os("ZEROGRID_FACE_PROBE_FACES").expect("the file made of the trial");
    let bytes = std::fs::read(path).unwrap();
    let (records, rest) = bytes.as_chunks::<{ 4 * (6 + DIM) }>();
    assert!(rest.is_empty());
    let record = |record: &[u8; 4 * (6 + DIM)]| {
        let (number, rest) = record.split_at(4);
        let values: Vec<f32> = rest
            .as_chunks()
            .0
            .iter()
            .map(|b| f32::from_le_bytes(*b))
            .collect();
        let print = values[5..]
            .iter()
            .flat_map(|v| ((v * 32767.0).round() as i16).to_le_bytes());
        let print = Print::from_bytes(&print.collect::<Vec<_>>()).unwrap();
        (
            u32::from_le_bytes(number.try_into().unwrap()),
            values[..4].try_into().unwrap(),
            print,
        )
    };
    records.iter().map(record).collect()
}

fn photo(number: u32) -> RgbImage {
    // Only the number: the path says whose photos these are.
    let path = folder().join("test").join(format!("{number:03}.jpg"));
    image::open(path)
        .unwrap_or_else(|_| panic!("photo {number} cannot be read"))
        .into_rgb8()
}

fn overlap(a: &[f32; 4], b: &[f32; 4]) -> f32 {
    let area = |r: &[f32; 4]| (r[2] - r[0]).max(0.0) * (r[3] - r[1]).max(0.0);
    let shared = area(&[
        a[0].max(b[0]),
        a[1].max(b[1]),
        a[2].min(b[2]),
        a[3].min(b[3]),
    ]);
    shared / (area(a) + area(b) - shared)
}

/// What `work` gives for each photo, in this order, by so many threads.
fn by_threads<T: Send>(
    photos: &[RgbImage],
    threads: usize,
    work: impl Fn(&RgbImage) -> T + Sync,
) -> Vec<T> {
    let next = AtomicUsize::new(0);
    let one = || {
        let take = || photos.get(next.fetch_add(1, Ordering::Relaxed));
        let at = |photo: &RgbImage| photos.iter().position(|p| std::ptr::eq(p, photo)).unwrap();
        std::iter::from_fn(take)
            .map(|photo| (at(photo), work(photo)))
            .collect::<Vec<_>>()
    };
    let mut all: Vec<(usize, T)> = std::thread::scope(|scope| {
        let running: Vec<_> = (0..threads).map(|_| scope.spawn(one)).collect();
        running
            .into_iter()
            .flat_map(|thread| thread.join().unwrap())
            .collect()
    });
    all.sort_by_key(|(at, _)| *at);
    all.into_iter().map(|(_, result)| result).collect()
}

/// `VmRSS` or `VmHWM` of this process in MB.
fn memory(what: &str) -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let line = status
        .lines()
        .find_map(|line| line.strip_prefix(what))
        .unwrap_or_default();
    line.trim_matches(|c: char| !c.is_ascii_digit())
        .parse::<u64>()
        .unwrap_or_default()
        / 1024
}

fn forget_highest_memory() {
    let _ = std::fs::write("/proc/self/clear_refs", "5");
}

#[test]
#[ignore = "needs the private trial in ZEROGRID_FACE_PROBE"]
fn faces_and_prints_are_those_of_the_trial() {
    let model = Model::open(&folder().join("models/auraface.onnx")).unwrap();
    let mut photos: BTreeMap<u32, Vec<Known>> = BTreeMap::new();
    for (number, [x, y, w, h], print) in known() {
        let area = [x, y, x + w, y + h];
        photos.entry(number).or_default().push(Known {
            area,
            width: w,
            print,
        });
    }
    let pictures: Vec<RgbImage> = photos.keys().map(|number| photo(*number)).collect();
    let got = by_threads(&pictures, 8, |photo| model.faces(photo).unwrap());

    let (mut large, mut found, mut more) = (0, 0, 0);
    let mut likenesses = Vec::new();
    for ((known, picture), faces) in photos.values_mut().zip(&pictures).zip(&got) {
        let (width, height) = (picture.width() as f32, picture.height() as f32);
        for known in known.iter_mut() {
            let [left, top, right, bottom] = known.area;
            known.area = [
                left.max(0.0),
                top.max(0.0),
                right.min(width),
                bottom.min(height),
            ];
        }
        let area = |face: &Face| {
            let a = face.area;
            [
                a.x * width,
                a.y * height,
                (a.x + a.w) * width,
                (a.y + a.h) * height,
            ]
        };
        for known in known.iter().filter(|known| known.width >= 40.0) {
            large += 1;
            let near = faces
                .iter()
                .map(|face| (overlap(&area(face), &known.area), face));
            if let Some((_, face)) = near
                .filter(|(shared, _)| *shared >= 0.7)
                .max_by(|a, b| a.0.total_cmp(&b.0))
            {
                found += 1;
                likenesses.push(face.print.likeness(&known.print));
            }
        }
        let new = |face: &&Face| known.iter().all(|k| overlap(&area(face), &k.area) < 0.7);
        more += faces.iter().filter(new).count();
    }
    likenesses.sort_by(f32::total_cmp);
    let alike = likenesses
        .iter()
        .filter(|likeness| **likeness >= 0.99)
        .count();
    println!(
        "{} photos with faces, {large} faces from 40 pixels",
        photos.len()
    );
    println!("found {found}, others {more}");
    println!("{alike} prints with a likeness from 0.99");
    println!("the least {:?}", &likenesses[..likenesses.len().min(8)]);
    println!("in the middle {}", likenesses[likenesses.len() / 2]);
    assert!(found * 100 >= large * 98);
    assert!(more * 100 <= large * 2);
    assert!(alike * 100 >= likenesses.len() * 98);
    assert!(likenesses[0] >= 0.95);
}

#[test]
#[ignore = "needs the private trial in ZEROGRID_FACE_PROBE"]
fn speed_and_memory() {
    // Every eighth photo of the trial, with and without faces, decoded before.
    let pictures: Vec<RgbImage> = (0..48).map(|n| photo(n * 379 / 48)).collect();
    let before = memory("VmRSS:");
    forget_highest_memory();
    let start = Instant::now();
    let model = Model::open(&folder().join("models/auraface.onnx")).unwrap();
    println!(
        "opened in {:.1} s, takes {} MB, at most {} MB",
        start.elapsed().as_secs_f32(),
        memory("VmRSS:").saturating_sub(before),
        memory("VmHWM:").saturating_sub(before),
    );
    let mut last: Option<Vec<Vec<Vec<u8>>>> = None;
    for threads in [1, 8] {
        forget_highest_memory();
        let start = Instant::now();
        let got = by_threads(&pictures, threads, |photo| model.faces(photo).unwrap());
        let seconds = start.elapsed().as_secs_f32();
        println!(
            "{threads} threads: {:.2} photos a second with {} faces, at most {} MB, after it {} MB",
            pictures.len() as f32 / seconds,
            got.iter().map(Vec::len).sum::<usize>(),
            memory("VmHWM:").saturating_sub(before),
            memory("VmRSS:").saturating_sub(before),
        );
        let prints = |faces: &Vec<Face>| faces.iter().map(|face| face.print.to_bytes()).collect();
        let prints: Vec<Vec<Vec<u8>>> = got.iter().map(prints).collect();
        // Threads that share the model do not disturb each other.
        assert!(
            last.replace(prints.clone())
                .is_none_or(|last| last == prints)
        );
    }
    drop(model);
    println!("closed: {} MB", memory("VmRSS:").saturating_sub(before));
    // What the allocator keeps is used again: a second run does not add to it.
    for _ in 0..2 {
        let model = Model::open(&folder().join("models/auraface.onnx")).unwrap();
        by_threads(&pictures, 8, |photo| model.faces(photo).unwrap());
        drop(model);
        println!(
            "used again and closed: {} MB",
            memory("VmRSS:").saturating_sub(before)
        );
    }
}
