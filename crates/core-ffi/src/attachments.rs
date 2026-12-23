//! What messages carry along, for the apps: pictures, places, saved routes
//! and tours, that a live position begins or ends and how a call ended; and looking at and
//! taking over what others sent.
//!
//! Field for field the views of `core_app::attachments` and
//! `core_app::takeover`: ids as text, words (`here`, `waiting`, `loading`,
//! `not_fetched`, `failed` for where a file is, `tour` or `route` for what was
//! taken over) as the core names them.

use std::path::Path;

use core_app::{AttachmentFile, AttachmentView, PlacePoint, SentTourMessage, TakenKind, TakenOver};
use core_sync::content::CallOutcome;

use crate::messages::{contact_id, message_id};
use crate::plan::{LatLon, PlanResult, result_to, route_id};
use crate::track::track_id;
use crate::{CoreApp, CoreError};

/// What a message carries, as the conversation shows it.
#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum AttachmentInfo {
    Image {
        width: u32,
        height: u32,
        /// Where the file is, see [`file_name`].
        file: String,
    },
    Point {
        lat: f64,
        lon: f64,
        name: String,
        address: Option<String>,
    },
    Route {
        name: String,
        profile: String,
        distance_m: f64,
        ascent_m: Option<f64>,
        file: String,
        /// The own route made from it, if it lives here.
        taken: Option<String>,
    },
    Tour {
        name: Option<String>,
        activity: String,
        started_ms: Option<i64>,
        distance_m: Option<f64>,
        ascent_m: Option<f64>,
        /// Photos and notes known here so far.
        photos: u32,
        notes: u32,
        /// How many photos and notes were sent.
        parts: u32,
        /// How many of them are here with their file.
        parts_here: u32,
        /// What taking over again would still lack, and how many of those
        /// could be added now; 0 while there is no own tour.
        missing: u32,
        can_add: u32,
        file: String,
        /// The own tour made from it, if it lives here.
        taken: Option<String>,
    },
    /// The sender began to send the own live position, or no longer does.
    Live {
        begins: bool,
        /// When it ends by itself; `None` until it is stopped, and for an end.
        until_ms: Option<i64>,
        /// Whether the one that begins here goes on, as far as the messages
        /// of the conversation say.
        running: bool,
    },
    /// A voice call that is over.
    Call {
        /// `answered`, `no_answer`, `declined`, `busy`, `cancelled` or `failed`.
        outcome: String,
        /// How long one talked, if at all.
        duration_s: Option<u32>,
    },
    /// Of a newer version.
    Unknown,
}

/// A place to send.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PointInput {
    pub lat: f64,
    pub lon: f64,
    pub name: String,
    pub address: Option<String>,
}

/// A tour on its way to a contact.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SentMessageTourInfo {
    /// The message.
    pub id: String,
    /// How many photos and notes could not go along.
    pub left_out: u32,
}

/// A photo or note of a tour in a message.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PreviewMediaInfo {
    /// The part of the message; its file is `message_file` of it.
    pub id: String,
    /// `photo`, `voice` or `text`.
    pub kind: String,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
}

/// A tour in a message as it is shown before it is taken over.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct TourPreviewInfo {
    pub name: Option<String>,
    pub activity: String,
    pub segments: Vec<Vec<LatLon>>,
    pub media: Vec<PreviewMediaInfo>,
}

/// What a message was taken over as.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct TakenOverInfo {
    /// The own tour or route.
    pub item: String,
    /// `tour` or `route`.
    pub kind: String,
    /// How many photos and notes came with this call.
    pub added: u32,
    /// How many of those sent could not be taken yet.
    pub missing: u32,
    /// The tour or route was there before.
    pub existed: bool,
}

/// How a call ended, as the word it travels with.
fn outcome_name(outcome: CallOutcome) -> String {
    match outcome {
        CallOutcome::Answered => "answered",
        CallOutcome::NoAnswer => "no_answer",
        CallOutcome::Declined => "declined",
        CallOutcome::Busy => "busy",
        CallOutcome::Cancelled => "cancelled",
        CallOutcome::Failed => "failed",
    }
    .into()
}

/// Where a file is, as a word.
fn file_name(file: AttachmentFile) -> String {
    match file {
        AttachmentFile::Here => "here",
        AttachmentFile::Waiting => "waiting",
        AttachmentFile::Loading => "loading",
        AttachmentFile::NotFetched => "not_fetched",
        AttachmentFile::Failed => "failed",
    }
    .into()
}

impl From<AttachmentView> for AttachmentInfo {
    fn from(view: AttachmentView) -> Self {
        match view {
            AttachmentView::Image {
                width,
                height,
                file,
            } => AttachmentInfo::Image {
                width,
                height,
                file: file_name(file),
            },
            AttachmentView::Point {
                lat,
                lon,
                name,
                address,
            } => AttachmentInfo::Point {
                lat,
                lon,
                name,
                address,
            },
            AttachmentView::Route {
                name,
                profile,
                distance_m,
                ascent_m,
                file,
                taken,
            } => AttachmentInfo::Route {
                name,
                profile,
                distance_m,
                ascent_m,
                file: file_name(file),
                taken: taken.map(|id| id.to_string()),
            },
            AttachmentView::Tour {
                name,
                activity,
                started_at_ms,
                stats,
                photos,
                notes,
                parts,
                parts_here,
                file,
                taken,
                missing,
                can_add,
            } => AttachmentInfo::Tour {
                name,
                activity: activity.as_str().into(),
                started_ms: started_at_ms,
                distance_m: stats.as_ref().map(|s| s.distance_m),
                ascent_m: stats.as_ref().map(|s| s.ascent_m),
                photos,
                notes,
                parts,
                parts_here,
                missing,
                can_add,
                file: file_name(file),
                taken: taken.map(|id| id.to_string()),
            },
            AttachmentView::Live {
                begins,
                until_ms,
                running,
            } => AttachmentInfo::Live {
                begins,
                until_ms,
                running,
            },
            AttachmentView::Call {
                outcome,
                duration_s,
            } => AttachmentInfo::Call {
                outcome: outcome_name(outcome),
                duration_s,
            },
            AttachmentView::Unknown => AttachmentInfo::Unknown,
        }
    }
}

impl From<TakenOver> for TakenOverInfo {
    fn from(taken: TakenOver) -> Self {
        TakenOverInfo {
            item: taken.item.to_string(),
            kind: match taken.kind {
                TakenKind::Tour => "tour",
                TakenKind::Route => "route",
            }
            .into(),
            added: taken.added,
            missing: taken.missing,
            existed: taken.existed,
        }
    }
}

impl From<SentTourMessage> for SentMessageTourInfo {
    fn from(sent: SentTourMessage) -> Self {
        SentMessageTourInfo {
            id: sent.id.to_string(),
            left_out: sent.left_out,
        }
    }
}

#[uniffi::export]
impl CoreApp {
    /// Sends the prepared picture at `path` of `width` × `height` pixels to
    /// `peer` with `text`, which may be empty, and returns the id of the
    /// message; a copy of the file is kept. `attachment_too_large` above what
    /// a server takes, otherwise the errors of `message_send`. Call it off the
    /// main thread.
    pub fn message_send_picture(
        &self,
        peer: String,
        path: String,
        width: u32,
        height: u32,
        text: String,
    ) -> Result<String, CoreError> {
        let peer = contact_id(&peer)?;
        let id = self
            .app
            .send_picture(peer, Path::new(&path), width, height, &text)?;
        Ok(id.to_string())
    }

    /// Sends a place to `peer`, see `message_send_picture`. Call it off the
    /// main thread.
    pub fn message_send_point(
        &self,
        peer: String,
        point: PointInput,
        text: String,
    ) -> Result<String, CoreError> {
        let point = PlacePoint {
            lat: point.lat,
            lon: point.lon,
            name: point.name,
            address: point.address,
        };
        Ok(self
            .app
            .send_point(contact_id(&peer)?, &point, &text)?
            .to_string())
    }

    /// Sends the saved route `route` with its plan to `peer`, see
    /// `message_send_picture`; `attachment_not_here` while its plan is not on
    /// this device. Call it off the main thread.
    pub fn message_send_route(
        &self,
        peer: String,
        route: String,
        text: String,
    ) -> Result<String, CoreError> {
        let id = self
            .app
            .send_route(contact_id(&peer)?, route_id(&route)?, &text)?;
        Ok(id.to_string())
    }

    /// Sends the finished tour `track` to `peer`, `with_media` with its
    /// photos and notes, see `message_send_picture`. Call it off the main
    /// thread.
    pub fn message_send_tour(
        &self,
        peer: String,
        track: String,
        with_media: bool,
        text: String,
    ) -> Result<SentMessageTourInfo, CoreError> {
        let sent = self
            .app
            .send_tour(contact_id(&peer)?, track_id(&track)?, with_media, &text)?;
        Ok(sent.into())
    }

    /// The absolute path of the file of a picture in a message, or of a photo
    /// or voice note of a tour in one (`id` is the part); `None` unless it is
    /// here, or if `id` is no id. Call it off the main thread.
    pub fn message_file(&self, id: String) -> Option<String> {
        let path = self.app.message_file(message_id(&id).ok()?)?;
        path.to_str().map(str::to_owned)
    }

    /// Wants the files of a message and of its parts, `force` also over
    /// mobile data, and tries those that failed again; a round to fetch them
    /// is asked for. Call it off the main thread.
    pub fn message_fetch(&self, id: String, force: bool) -> Result<(), CoreError> {
        Ok(self.app.fetch_message_files(message_id(&id)?, force)?)
    }

    /// The tour in the message `id`, to be looked at; nothing is stored.
    /// `attachment_not_here` while its points are not on this device,
    /// `attachment_damaged` if they cannot be read. Call it off the main
    /// thread.
    pub fn message_tour(&self, id: String) -> Result<TourPreviewInfo, CoreError> {
        let tour = self.app.message_tour(message_id(&id)?)?;
        let line = |line: &Vec<[f64; 2]>| {
            let point = |&[lon, lat]: &[f64; 2]| LatLon { lat, lon };
            line.iter().map(point).collect()
        };
        Ok(TourPreviewInfo {
            name: tour.name,
            activity: tour.activity.as_str().into(),
            segments: tour.line.iter().map(line).collect(),
            media: tour
                .media
                .into_iter()
                .map(|medium| PreviewMediaInfo {
                    id: medium.id.to_string(),
                    kind: medium.kind.as_str().into(),
                    lat: medium.lat,
                    lon: medium.lon,
                })
                .collect(),
        })
    }

    /// The route in the message `id`, to be looked at, shortened as
    /// `load_route` does; the planned route stays as it is. Errors as of
    /// `message_tour`, except that a message with no route in it gives
    /// `storage`. Call it off the main thread.
    pub fn message_route(&self, id: String) -> Result<PlanResult, CoreError> {
        Ok(result_to(&self.app.message_route(message_id(&id)?)?))
    }

    /// Makes the tour or route in the message `id`, one of another account,
    /// an own one; `not_a_takeover` for any other message, otherwise the
    /// errors of `message_tour`. Call it off the main thread.
    pub fn message_take_over(&self, id: String) -> Result<TakenOverInfo, CoreError> {
        Ok(self.app.take_over(message_id(&id)?)?.into())
    }

    /// Whether this device sends pictures as they are instead of made
    /// smaller. Call it off the main thread.
    pub fn message_full_pictures(&self) -> Result<bool, CoreError> {
        Ok(self.app.full_pictures()?)
    }

    /// Sets what `message_full_pictures` tells. Call it off the main thread.
    pub fn message_set_full_pictures(&self, on: bool) -> Result<(), CoreError> {
        Ok(self.app.set_full_pictures(on)?)
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use core_app::MediaInput;
    use core_storage::{MediaKind, MediaSource};

    use core_app::AttachmentView;
    use core_sync::content::CallOutcome;

    use super::{AttachmentInfo, PointInput};
    use crate::account::tests::{Dir, open};
    use crate::messages::tests::{Pair, all_sent, pair, round, wait_until};
    use crate::{CoreApp, LatLon, LegInput, PlanInput, StatsQuery};

    /// A bike tour with a section on foot.
    const GPX: &str = r#"<?xml version="1.0"?><gpx version="1.1" creator="t"
 xmlns="http://www.topografix.com/GPX/1/1"><trk><name>Runde</name><type>bike</type>
 <trkseg><trkpt lat="47.0" lon="11"><time>2026-01-15T08:00:00Z</time></trkpt>
 <trkpt lat="47.001" lon="11"><time>2026-01-15T08:01:00Z</time></trkpt></trkseg>
 <trkseg><trkpt lat="47.002" lon="11.5"><time>2026-01-15T08:10:00Z</time></trkpt>
 <trkpt lat="47.003" lon="11.5"><time>2026-01-15T08:11:00Z</time></trkpt></trkseg>
 </trk></gpx>"#;

    /// An imported tour of alex with one photo and one note.
    fn tour_with_media(app: &CoreApp) -> String {
        let track = app.app.import_gpx(GPX, None).unwrap()[0].id;
        let file = format!("{}.jpg", uuid::Uuid::now_v7());
        std::fs::write(app.app.media_dir().join(&file), b"photo bytes").unwrap();
        let input = |kind, source, file: Option<String>, text: Option<&str>| MediaInput {
            kind,
            source,
            file,
            text: text.map(str::to_owned),
            time_ms: Some(1_768_464_060_000),
            lat: Some(47.0),
            lon: Some(11.0),
        };
        let photo = input(
            MediaKind::Photo,
            MediaSource::Library,
            Some(format!("media/{file}")),
            None,
        );
        app.app.add_track_media(track, Some(0), photo).unwrap();
        let note = input(MediaKind::Text, MediaSource::Typed, None, Some("Gipfel"));
        app.app.add_track_media(track, None, note).unwrap();
        track.to_string()
    }

    fn route_input(end_lat: f64) -> PlanInput {
        let at = |lat, lon| LatLon { lat, lon };
        PlanInput {
            waypoints: vec![at(47.0, 11.0), at(end_lat, 11.0)],
            legs: vec![LegInput {
                profile: "manual".into(),
                options: vec![],
            }],
            stage_ends: vec![],
        }
    }

    fn saved_route(app: &CoreApp, name: &str) -> String {
        saved_route_to(app, name, 47.01)
    }

    fn saved_route_to(app: &CoreApp, name: &str, end_lat: f64) -> String {
        app.start_new_route();
        app.plan_route(route_input(end_lat)).unwrap();
        let saved = app.save_route_as_new(name.into(), route_input(end_lat));
        saved.unwrap().id
    }

    /// Waits until kim has the message `id` of alex and returns it.
    fn at_kim(p: &Pair, id: &str) -> crate::MessageInfo {
        let mut found = None;
        wait_until("the message at kim", || {
            round(&p.kim);
            let list = p.kim.message_list(p.alex_id.clone()).unwrap();
            found = list.into_iter().find(|m| m.id == id);
            found.is_some()
        });
        found.unwrap()
    }

    #[test]
    fn calls_cross_the_boundary() {
        let words = [
            (CallOutcome::Answered, Some(272), "answered"),
            (CallOutcome::NoAnswer, None, "no_answer"),
            (CallOutcome::Declined, None, "declined"),
            (CallOutcome::Busy, None, "busy"),
            (CallOutcome::Cancelled, None, "cancelled"),
            (CallOutcome::Failed, None, "failed"),
        ];
        for (outcome, duration_s, word) in words {
            let view = AttachmentView::Call {
                outcome,
                duration_s,
            };
            let outcome = word.to_owned();
            assert_eq!(
                AttachmentInfo::from(view),
                AttachmentInfo::Call {
                    outcome,
                    duration_s
                }
            );
        }
    }

    #[test]
    fn each_attachment_crosses_the_boundary() {
        let p = pair("att-cross");
        let dir = p._dir.sub("files").join("cross.jpg");
        std::fs::write(&dir, b"jpeg bytes").unwrap();

        let id = p
            .alex
            .message_send_picture(
                p.kim_id.clone(),
                dir.display().to_string(),
                640,
                480,
                String::new(),
            )
            .unwrap();
        let message = at_kim(&p, &id);
        assert_eq!(message.text, "");
        assert!(matches!(
            message.attachment,
            Some(AttachmentInfo::Image {
                width: 640,
                height: 480,
                ..
            })
        ));
        assert_eq!(
            p.kim.message_chats().unwrap()[0].last_attachment.as_deref(),
            Some("image")
        );

        let point = PointInput {
            lat: 47.5,
            lon: 11.25,
            name: "Hütte".into(),
            address: Some("Weg 1".into()),
        };
        let id = p
            .alex
            .message_send_point(p.kim_id.clone(), point, String::new())
            .unwrap();
        let message = at_kim(&p, &id);
        assert_eq!(message.text, "");
        assert_eq!(
            message.attachment,
            Some(AttachmentInfo::Point {
                lat: 47.5,
                lon: 11.25,
                name: "Hütte".into(),
                address: Some("Weg 1".into()),
            })
        );
        assert_eq!(
            p.kim.message_chats().unwrap()[0].last_attachment.as_deref(),
            Some("point")
        );

        let route = saved_route(&p.alex, "Zum See");
        let id = p
            .alex
            .message_send_route(p.kim_id.clone(), route, "Schau".into())
            .unwrap();
        let message = at_kim(&p, &id);
        assert_eq!(message.text, "Schau");
        match message.attachment {
            Some(AttachmentInfo::Route {
                name,
                profile,
                distance_m,
                taken,
                ..
            }) => {
                assert_eq!(name, "Zum See");
                assert_eq!(profile, "manual");
                assert!(distance_m > 1000.0);
                assert_eq!(taken, None);
            }
            other => panic!("not a route: {other:?}"),
        }
        assert_eq!(
            p.kim.message_chats().unwrap()[0].last_attachment.as_deref(),
            Some("route")
        );

        let track = tour_with_media(&p.alex);
        let sent = p
            .alex
            .message_send_tour(p.kim_id.clone(), track, true, String::new())
            .unwrap();
        assert_eq!(sent.left_out, 0);
        let message = at_kim(&p, &sent.id);
        assert_eq!(message.text, "");
        match message.attachment {
            Some(AttachmentInfo::Tour {
                name,
                activity,
                started_ms,
                distance_m,
                parts,
                missing,
                can_add,
                taken,
                ..
            }) => {
                assert_eq!(name.as_deref(), Some("Runde"));
                assert_eq!(activity, "bike");
                assert!(started_ms.is_some());
                assert!(distance_m.is_some());
                assert_eq!(parts, 2);
                assert_eq!(missing, 0);
                assert_eq!(can_add, 0);
                assert_eq!(taken, None);
            }
            other => panic!("not a tour: {other:?}"),
        }
        assert_eq!(
            p.kim.message_chats().unwrap()[0].last_attachment.as_deref(),
            Some("tour")
        );
        all_sent(&p.alex, &p.kim_id);
        let own = p.alex.message_list(p.kim_id.clone()).unwrap();
        assert!(own.iter().all(|m| m.files_waiting == 0));
    }

    #[test]
    fn points_are_fetched_when_asked() {
        let p = pair("att-fetch");
        let track = tour_with_media(&p.alex);
        let id = p
            .alex
            .message_send_tour(p.kim_id.clone(), track, false, String::new())
            .unwrap()
            .id;
        let file = |m: &crate::MessageInfo| match &m.attachment {
            Some(AttachmentInfo::Tour { file, .. }) => file.clone(),
            other => panic!("not a tour: {other:?}"),
        };
        // The message may come before its file reaches the server.
        wait_until("the file at the server", || {
            round(&p.kim);
            file(&at_kim(&p, &id)) == "not_fetched"
        });
        let error = p.kim.message_tour(id.clone()).unwrap_err();
        assert_eq!(error.code(), "attachment_not_here");

        p.kim.message_fetch(id.clone(), true).unwrap();
        wait_until("the points", || {
            round(&p.kim);
            file(&at_kim(&p, &id)) == "here"
        });
        let preview = p.kim.message_tour(id.clone()).unwrap();
        assert_eq!(preview.name.as_deref(), Some("Runde"));
        assert_eq!(preview.activity, "bike");
        assert_eq!(preview.segments.len(), 2);
        assert_eq!(preview.segments[0].len(), 2);
        assert!(preview.media.is_empty());

        // Looking at a route leaves the planned one alone.
        let planned = saved_route_to(&p.kim, "Eigene", 47.02);
        let before = p.kim.planned_route().unwrap();
        assert_eq!(p.kim.loaded_route_id(), Some(planned));
        let route = saved_route(&p.alex, "Zum See");
        let route_msg = p
            .alex
            .message_send_route(p.kim_id.clone(), route, String::new())
            .unwrap();
        at_kim(&p, &route_msg);
        p.kim.message_fetch(route_msg.clone(), true).unwrap();
        wait_until("the plan", || {
            round(&p.kim);
            p.kim.message_route(route_msg.clone()).is_ok()
        });
        let shown = p.kim.message_route(route_msg).unwrap();
        assert_eq!(shown.legs.len(), 1);
        assert_eq!(p.kim.planned_route().unwrap(), before);
        assert_ne!(shown.request, before.request);
    }

    #[test]
    fn taking_over_and_counting() {
        let p = pair("att-take");
        let track = tour_with_media(&p.alex);
        let id = p
            .alex
            .message_send_tour(p.kim_id.clone(), track, true, String::new())
            .unwrap()
            .id;
        at_kim(&p, &id);
        p.kim.message_fetch(id.clone(), true).unwrap();
        wait_until("the tour", || {
            round(&p.kim);
            p.kim.message_tour(id.clone()).is_ok()
        });
        let taken = p.kim.message_take_over(id.clone()).unwrap();
        assert_eq!(taken.kind, "tour");
        assert!(!taken.existed);
        assert_eq!(taken.added + taken.missing, 2);

        let tours = p.kim.list_tracks().unwrap();
        assert_eq!(tours.len(), 1);
        assert_eq!(tours[0].id, taken.item);
        assert_eq!(tours[0].taken_from.as_deref(), Some("Alex"));
        assert!(!tours[0].counts);
        let query = || StatsQuery {
            period: None,
            previous: None,
            bars: vec![],
            metric: "time".into(),
        };
        assert_eq!(p.kim.tour_statistics(query()).unwrap().sums.tours, 0);

        p.kim.set_track_counts(taken.item.clone(), true).unwrap();
        assert!(p.kim.list_tracks().unwrap()[0].counts);
        assert_eq!(p.kim.tour_statistics(query()).unwrap().sums.tours, 1);

        // An own tour cannot be set.
        let own = p.alex.list_tracks().unwrap()[0].id.clone();
        assert!(p.alex.list_tracks().unwrap()[0].counts);
        let error = p.alex.set_track_counts(own, false).unwrap_err();
        assert_eq!(error.code(), "not_a_takeover");

        // The route made from a message says where it comes from.
        let route = saved_route(&p.alex, "Zum See");
        let route_msg = p
            .alex
            .message_send_route(p.kim_id.clone(), route, String::new())
            .unwrap();
        at_kim(&p, &route_msg);
        p.kim.message_fetch(route_msg.clone(), true).unwrap();
        wait_until("the plan", || {
            round(&p.kim);
            p.kim.message_route(route_msg.clone()).is_ok()
        });
        let taken = p.kim.message_take_over(route_msg).unwrap();
        assert_eq!(taken.kind, "route");
        let routes = p.kim.saved_routes().unwrap();
        assert_eq!(routes[0].id, taken.item);
        assert_eq!(routes[0].taken_from.as_deref(), Some("Alex"));
    }

    #[test]
    fn a_picture_file_has_a_path() {
        let p = pair("att-picture");
        let path = p._dir.sub("files").join("pic.jpg");
        std::fs::write(&path, b"jpeg bytes").unwrap();
        let id = p
            .alex
            .message_send_picture(
                p.kim_id.clone(),
                path.display().to_string(),
                10,
                20,
                String::new(),
            )
            .unwrap();
        // Own side: the copy is there at once.
        let own = p.alex.message_file(id.clone()).unwrap();
        assert!(Path::new(&own).is_absolute());
        assert_eq!(std::fs::read(&own).unwrap(), b"jpeg bytes");

        at_kim(&p, &id);
        p.kim.message_fetch(id.clone(), true).unwrap();
        wait_until("the picture", || {
            round(&p.kim);
            p.kim.message_file(id.clone()).is_some()
        });
        let theirs = p.kim.message_file(id.clone()).unwrap();
        assert!(Path::new(&theirs).is_absolute());
        assert_eq!(std::fs::read(&theirs).unwrap(), b"jpeg bytes");
        assert_eq!(p.kim.message_file("x".into()), None);
        assert_eq!(p.kim.message_file(uuid::Uuid::now_v7().to_string()), None);
    }

    #[test]
    fn errors_keep_their_codes() {
        let p = pair("att-errors");
        let kim = p.kim_id.clone();
        let code = |e: crate::CoreError| e.code().to_owned();

        let missing = p._dir.sub("files").join("no-such-file.jpg");
        let error = p
            .alex
            .message_send_picture(
                kim.clone(),
                missing.display().to_string(),
                1,
                1,
                String::new(),
            )
            .unwrap_err();
        assert_eq!(code(error), "media_file");
        let big = p._dir.sub("files").join("big.jpg");
        let file = std::fs::File::create(&big).unwrap();
        file.set_len(core_sync::store::MAX_FILE_BYTES + 1).unwrap();
        let error = p
            .alex
            .message_send_picture(kim.clone(), big.display().to_string(), 1, 1, String::new())
            .unwrap_err();
        assert_eq!(code(error), "attachment_too_large");

        // Taking over what is no takeover: a message of one's own.
        let own = p
            .alex
            .message_send_point(
                kim.clone(),
                PointInput {
                    lat: 1.0,
                    lon: 2.0,
                    name: "Hier".into(),
                    address: None,
                },
                String::new(),
            )
            .unwrap();
        let error = p.alex.message_take_over(own).unwrap_err();
        assert_eq!(code(error), "not_a_takeover");

        // The points of a tour that kim has not fetched; a tour is no route.
        let track = tour_with_media(&p.alex);
        let id = p
            .alex
            .message_send_tour(kim.clone(), track, false, String::new())
            .unwrap()
            .id;
        at_kim(&p, &id);
        assert_eq!(
            code(p.kim.message_tour(id.clone()).unwrap_err()),
            "attachment_not_here"
        );
        assert_eq!(
            code(p.kim.message_route(id.clone()).unwrap_err()),
            "storage"
        );

        // Its points are fetched but damaged.
        p.kim.message_fetch(id.clone(), true).unwrap();
        wait_until("the points", || {
            round(&p.kim);
            p.kim.message_tour(id.clone()).is_ok()
        });
        let files = p._dir.sub("kim").join("chat");
        let mut damaged = 0;
        for account in std::fs::read_dir(&files).unwrap() {
            for file in std::fs::read_dir(account.unwrap().path()).unwrap() {
                std::fs::write(file.unwrap().path(), b"not points").unwrap();
                damaged += 1;
            }
        }
        assert_eq!(damaged, 1);
        assert_eq!(
            code(p.kim.message_tour(id.clone()).unwrap_err()),
            "attachment_damaged"
        );

        for bad in [
            p.kim.message_tour("x".into()).unwrap_err(),
            p.kim.message_route("x".into()).unwrap_err(),
            p.kim.message_take_over("x".into()).unwrap_err(),
            p.kim.message_fetch("x".into(), false).unwrap_err(),
        ] {
            assert_eq!(code(bad), "message_id");
        }
        let error = p
            .alex
            .message_send_tour("x".into(), track_of(&p), true, String::new())
            .unwrap_err();
        assert_eq!(code(error), "contact_id");
        // A route that is not there.
        let error = p
            .alex
            .message_send_route(kim, uuid::Uuid::now_v7().to_string(), String::new())
            .unwrap_err();
        assert_eq!(code(error), "storage");
    }

    fn track_of(p: &Pair) -> String {
        p.alex.list_tracks().unwrap()[0].id.clone()
    }

    #[test]
    fn the_switch_is_kept() {
        let dir = Dir::new("att-switch");
        let data = dir.sub("app");
        let app = open(&data);
        assert!(!app.message_full_pictures().unwrap());
        app.message_set_full_pictures(true).unwrap();
        assert!(app.message_full_pictures().unwrap());
        drop(app);
        let again = open(&data);
        assert!(again.message_full_pictures().unwrap());
        again.message_set_full_pictures(false).unwrap();
        assert!(!again.message_full_pictures().unwrap());
    }
}
