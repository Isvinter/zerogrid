//! The same GPX file imported on two devices of one account, with a real test
//! server and rounds run by hand (see `common::sync`).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::sync::World;
use core_app::{App, GpxImport, ImportMode};
use core_track::Activity;

/// A recorded hike of the past; `lat` tells one from another.
fn gpx(lat: u32) -> String {
    format!(
        r#"<gpx version="1.1" creator="t" xmlns="http://www.topografix.com/GPX/1/1">
<trk><name>Seeweg</name><type>hike</type><trkseg>
<trkpt lat="{lat}.000" lon="11"><time>2026-01-15T08:00:00Z</time></trkpt>
<trkpt lat="{lat}.001" lon="11"><time>2026-01-15T08:01:00Z</time></trkpt>
</trkseg></trk></gpx>"#
    )
}

fn take(app: &App, lat: u32) -> GpxImport {
    app.take_gpx(&gpx(lat), None, ImportMode::Default).unwrap()
}

#[test]
fn a_change_on_another_device_wins() {
    let world = World::new("gpx-twice");
    let (a, b) = (&world.a, &world.b);
    let changed = take(a, 47).imported[0].id;
    let deleted = take(a, 48).imported[0].id;
    world.round(a);
    a.rename_track(changed, "Runde mit Oma").unwrap();
    a.set_track_activity(changed, Activity::Bike).unwrap();
    a.delete_track(deleted).unwrap();
    world.round(a);

    // `b` has not fetched them yet and imports the same files.
    assert_eq!(take(b, 47).imported[0].id, changed);
    assert_eq!(take(b, 48).imported[0].id, deleted);
    world.round(b);
    world.round(a);
    for app in [a, b] {
        let tours = app.list_tracks().unwrap();
        assert_eq!(tours.len(), 1);
        assert_eq!(tours[0].id, changed);
        assert_eq!(tours[0].name.as_deref(), Some("Runde mit Oma"));
        assert_eq!(tours[0].activity, Activity::Bike);
    }

    // A later change on `b` still goes up.
    b.rename_track(changed, "Runde mit Emma").unwrap();
    world.round(b);
    world.round(a);
    for app in [a, b] {
        let tours = app.list_tracks().unwrap();
        assert_eq!(tours[0].name.as_deref(), Some("Runde mit Emma"));
    }
}
