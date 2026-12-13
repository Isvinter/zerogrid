//! Two accounts that write to each other, and what they send: alex (a Trail
//! `a` and a Base `b`) and kim (a Base `one` and a Trail `two`).

use std::path::PathBuf;

use core_app::{App, AttachmentView, LegSpec, MediaInput, MessageView, PlanRequest};
use core_routing::{Profile, RouteOptions};
use core_storage::{MediaKind, MediaSource};
use uuid::Uuid;

use super::position;
use super::sync::{Account, World};

pub const GPX: &str = r#"<?xml version="1.0"?><gpx version="1.1" creator="t"
 xmlns="http://www.topografix.com/GPX/1/1"><trk><name>Runde</name><type>hike</type>
 <trkseg><trkpt lat="47.0" lon="11"><time>2026-01-15T08:00:00Z</time></trkpt>
 <trkpt lat="47.001" lon="11"><time>2026-01-15T08:01:00Z</time></trkpt></trkseg>
 </trk></gpx>"#;

/// alex's world with kim as the second account, each in the other's contacts.
pub fn chat(name: &str) -> (World, Account) {
    let world = World::new(name);
    let kim = world.second_account("kim", "Kim");
    world.round(&world.b);
    world.round(&world.a);
    world.round_of(&kim.one, kim.user);
    world.round_of(&kim.two, kim.user);
    (world, kim)
}

pub fn kim_dir(world: &World, device: &str) -> PathBuf {
    world.dir.join("kim").join(device)
}

pub fn message(app: &App, peer: Uuid, id: Uuid) -> MessageView {
    let messages = app.chat_messages(peer).unwrap();
    messages.into_iter().find(|m| m.id == id).unwrap()
}

pub fn attachment(app: &App, peer: Uuid, id: Uuid) -> AttachmentView {
    message(app, peer, id).attachment.unwrap()
}

pub fn import(app: &App) -> Uuid {
    app.import_gpx(GPX, None).unwrap()[0].id
}

pub fn add(
    app: &App,
    track: Uuid,
    kind: MediaKind,
    bytes: Option<&[u8]>,
    text: Option<&str>,
) -> Uuid {
    let (source, ext) = match kind {
        MediaKind::Photo => (MediaSource::Library, "jpg"),
        MediaKind::Voice => (MediaSource::Spoken, "m4a"),
        MediaKind::Text => (MediaSource::Typed, "txt"),
    };
    let file = bytes.map(|bytes| {
        let name = format!("{}.{ext}", Uuid::now_v7());
        std::fs::write(app.media_dir().join(&name), bytes).unwrap();
        format!("media/{name}")
    });
    let input = MediaInput {
        kind,
        source,
        file,
        text: text.map(str::to_owned),
        time_ms: None,
        lat: Some(47.0),
        lon: Some(11.0),
    };
    let added = app.add_track_media(track, Some(0), input).unwrap();
    added.record.id
}

pub fn add_photo(app: &App, track: Uuid, bytes: &[u8]) -> Uuid {
    add(app, track, MediaKind::Photo, Some(bytes), None)
}

pub fn add_note(app: &App, track: Uuid, text: &str) -> Uuid {
    add(app, track, MediaKind::Text, None, Some(text))
}

pub fn save_route(app: &App, name: &str) -> Uuid {
    let request = PlanRequest {
        waypoints: vec![position(10.0, 32.0), position(50.0, 32.0)],
        legs: vec![LegSpec {
            profile: Profile::Manual,
            options: RouteOptions::default(),
        }],
        stage_ends: Vec::new(),
    };
    app.start_new_route();
    app.plan_route(&request).unwrap();
    app.save_planned_route_as_new(name, &request).unwrap().id
}
