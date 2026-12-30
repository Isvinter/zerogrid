use std::sync::atomic::AtomicUsize;

use face_prints::{DIM, Face as Found, ModelError};

use super::*;
use crate::calendar::LocalTime;

/// Finds faces by the colour of the photo and counts how often it is asked,
/// and by how many at a time.
#[derive(Default)]
struct Played {
    asked: AtomicUsize,
    now: AtomicUsize,
    most: AtomicUsize,
    fails: bool,
}

/// A print of somebody, a little different each time.
fn print(who: usize, other: u8) -> Print {
    let mut values = [0.0_f32; DIM];
    values[who] = 1.0;
    values[100 + usize::from(other)] = 0.3;
    let length = values.iter().map(|v| v * v).sum::<f32>().sqrt();
    let bytes = values
        .iter()
        .flat_map(|v| ((v / length * 32767.0).round() as i16).to_le_bytes());
    Print::from_bytes(&bytes.collect::<Vec<u8>>()).unwrap()
}

impl FaceFinder for Played {
    fn faces(&self, photo: &RgbImage) -> Result<Vec<Found>, ModelError> {
        self.asked.fetch_add(1, Ordering::SeqCst);
        let now = self.now.fetch_add(1, Ordering::SeqCst) + 1;
        self.most.fetch_max(now, Ordering::SeqCst);
        std::thread::sleep(std::time::Duration::from_millis(5));
        self.now.fetch_sub(1, Ordering::SeqCst);
        if self.fails {
            return Err(ModelError::Failed);
        }
        // Red says who, green that person 9 is there too, blue which photo.
        let [red, green, blue] = photo.get_pixel(5, 5).0;
        let face = |who: usize, x: f32| Found {
            area: Area {
                x,
                y: 0.2,
                w: 0.1,
                h: 0.2,
            },
            width_px: 80,
            score: 0.9,
            print: print(who, blue / 8),
        };
        let mut faces = Vec::new();
        if red > 20 {
            faces.push(face(usize::from(red / 40), 0.1));
        }
        if green > 100 {
            faces.push(face(9, 0.6));
        }
        Ok(faces)
    }
}

/// Photos of one colour, as PNG so that it stays.
fn photos(dir: &Path, colours: &[[u8; 3]]) -> Vec<Dated> {
    let photo = |(at, colour): (usize, &[u8; 3])| {
        let file = dir.join(format!("{at}.ppm"));
        let picture = RgbImage::from_pixel(40, 30, image::Rgb(*colour));
        picture.save(&file).unwrap();
        let png = dir.join(format!("{at}.png"));
        let mut to_png = Command::new("ffmpeg");
        to_png.args(["-v", "error", "-i"]).arg(&file).arg(&png);
        picture_tools::run(&mut to_png, TOOLS.limit).unwrap();
        let mut print = [0; 32];
        print[0] = at as u8;
        Dated {
            id: Uuid::from_u128(1000 - at as u128),
            print,
            file: png,
            taken: LocalTime(at as i64 * 86_400_000),
        }
    };
    colours.iter().enumerate().map(photo).collect()
}

fn family() -> Vec<[u8; 3]> {
    // Seven of one person, on three of them with person 9; four of another, two
    // of a third, and a view.
    let first = (0..7).map(|i| [50, if i < 3 { 200 } else { 0 }, 8 * i + 4]);
    let second = (7..11).map(|i| [130, 0, 8 * i + 4]);
    let third = (11..13).map(|i| [210, 0, 8 * i + 4]);
    first.chain(second).chain(third).chain([[0; 3]]).collect()
}

fn found(photos: &[Dated], finder: &Played, work: &Work) -> People {
    find(photos, finder, work, &|_, _| {}).unwrap()
}

#[test]
fn persons_have_numbers_by_their_size() {
    let dir = tempfile::tempdir().unwrap();
    let photos = photos(dir.path(), &family());
    let finder = Played::default();
    let work = Work::open(None, None).unwrap();
    let told = Mutex::new(Vec::new());
    let tell = |n, all| told.lock().unwrap().push((n, all));
    let people = find(&photos, &finder, &work, &tell).unwrap();
    // Two photos of the third are too few.
    assert_eq!(people.sizes, [7, 4, 3]);
    let on = |at: usize| people.on_photos.get(&photos[at].id).cloned();
    let first = on(0).unwrap();
    assert_eq!(first.persons, [1, 3]);
    assert_eq!(first.faces, [[0.1, 0.2, 0.1, 0.2], [0.6, 0.2, 0.1, 0.2]]);
    assert_eq!(on(5).unwrap().persons, [1]);
    assert_eq!(on(8).unwrap().persons, [2]);
    // A face nobody is known for still must not be cut.
    let stranger = on(12).unwrap();
    assert_eq!((stranger.persons.len(), stranger.faces.len()), (0, 1));
    assert!(on(13).is_none());
    let expected: Vec<_> = (1..=14).map(|n| (n, 14)).collect();
    assert_eq!(told.into_inner().unwrap(), expected);
}

#[test]
fn the_numbers_are_the_same_in_every_run() {
    let dir = tempfile::tempdir().unwrap();
    let mut photos = photos(dir.path(), &family());
    let kept = dir.path().join("work");
    let finder = Played::default();
    let work = Work::open(Some(&kept), None).unwrap();
    let first = found(&photos, &finder, &work);
    let asked = finder.asked.load(Ordering::SeqCst);
    assert_eq!(asked, 14);
    // From what is kept, and once more anew, in whatever order they come.
    photos.reverse();
    let again = Work::open(Some(&kept), Some("a model")).unwrap();
    let anew = Work::open(None, None).unwrap();
    for (work, asked) in [(again, 14), (anew, 28)] {
        let people = found(&photos, &finder, &work);
        assert_eq!(people.sizes, first.sizes);
        assert!(people.on_photos == first.on_photos);
        assert_eq!(finder.asked.load(Ordering::SeqCst), asked);
    }
}

#[test]
fn at_most_eight_threads_look_for_faces() {
    let dir = tempfile::tempdir().unwrap();
    let photos = photos(dir.path(), &[[50, 0, 0]; 40]);
    let finder = Played::default();
    found(&photos, &finder, &Work::open(None, None).unwrap());
    let most = finder.most.load(Ordering::SeqCst);
    assert!((1..=8).contains(&most), "{most}");
}

#[test]
fn a_photo_that_cannot_be_read_has_no_faces() {
    let dir = tempfile::tempdir().unwrap();
    let photos = photos(dir.path(), &[[50, 0, 0]; 3]);
    std::fs::write(&photos[0].file, "no picture").unwrap();
    std::fs::remove_file(&photos[1].file).unwrap();
    let finder = Played::default();
    let people = found(&photos, &finder, &Work::open(None, None).unwrap());
    assert_eq!(people.on_photos.len(), 1);
}

#[test]
fn a_model_that_fails_ends_the_search() {
    let dir = tempfile::tempdir().unwrap();
    let photos = photos(dir.path(), &[[50, 0, 0]; 40]);
    let finder = Played {
        fails: true,
        ..Played::default()
    };
    let work = Work::open(None, None).unwrap();
    let why = find(&photos, &finder, &work, &|_, _| {}).err().unwrap();
    assert!(why.starts_with("Die Suche nach Gesichtern"), "{why}");
    assert!(finder.asked.load(Ordering::SeqCst) <= 8);
}
