//! Desktop shell. Contains wiring only; all logic lives in the `core-*` crates.

mod account;
mod airspace;
mod body;
mod book_job;
mod book_models;
mod book_pages;
mod book_selftest;
mod books;
mod build;
mod calendar_selftest;
mod calendars;
mod close;
mod commands;
mod data_adoption;
mod error;
mod events;
mod faces;
mod flights;
mod following;
mod library;
mod library_selftest;
mod live;
mod making;
mod media;
mod messages;
mod model_download;
mod pack;
mod page_photos;
mod page_pictures;
mod pdf_file;
mod people_selftest;
mod photo_labels;
mod photo_selftest;
mod pictures;
mod publish;
mod review_selftest;
mod reviews;
mod selftest;
mod share;
mod stats;
mod sync;
mod tiles;
mod tour_check;
mod tour_check_selftest;
mod tour_photos_selftest;
mod tours;
mod transfer;
mod whisper;

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use core_app::{App, ReceiverOptions};
use tauri::Manager;

use following::Following;

/// Overrides the directory holding the database (default: the per-user app data directory).
const DATA_DIR_ENV: &str = "OUTDOOR_DATA_DIR";

fn data_dir(app: &tauri::App) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let dir = match std::env::var_os(DATA_DIR_ENV) {
        Some(dir) => PathBuf::from(dir),
        None => app.path().app_data_dir()?,
    };
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

fn main() -> ExitCode {
    // Before anything else, as the data is opened and may be moved below.
    if let Err(reason) = selftest::check()
        .and_then(|()| book_selftest::check_folder())
        .and_then(|()| photo_selftest::check_folder())
        .and_then(|()| library_selftest::check_folder())
        .and_then(|()| people_selftest::check_folder())
        .and_then(|()| calendar_selftest::check_folder())
        .and_then(|()| review_selftest::check_folder())
        .and_then(|()| tour_photos_selftest::check_folder())
        .and_then(|()| tour_check_selftest::check_folder())
    {
        println!("{}", serde_json::json!({ "ok": false, "error": reason }));
        return ExitCode::FAILURE;
    }
    let data_override = std::env::var_os(DATA_DIR_ENV);
    let data_root = dirs::data_dir();
    if let Err(error) =
        data_adoption::adopt_user_data(data_override.as_deref(), data_root.as_deref())
    {
        eprintln!(
            "Die Daten konnten nicht von {} nach {} übernommen werden: {error}. \
             Die alten Daten sind unverändert.",
            data_adoption::LEGACY_DIR_NAME,
            data_adoption::CURRENT_DIR_NAME,
        );
        return ExitCode::FAILURE;
    }
    let result = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .register_asynchronous_uri_scheme_protocol(tiles::SCHEME, |context, request, responder| {
            // Tiles are read from disk; keep that off the UI thread.
            let handle = context.app_handle().clone();
            tauri::async_runtime::spawn_blocking(move || {
                responder.respond(tiles::respond(&handle, &request));
            });
        })
        .register_asynchronous_uri_scheme_protocol(media::SCHEME, |context, request, responder| {
            // Reads files and may run ffmpeg; keep that off the UI thread.
            let handle = context.app_handle().clone();
            tauri::async_runtime::spawn_blocking(move || {
                responder.respond(media::respond(&handle, &request));
            });
        })
        .register_asynchronous_uri_scheme_protocol(
            library::media::SCHEME,
            |context, request, responder| {
                // As for the media.
                let handle = context.app_handle().clone();
                tauri::async_runtime::spawn_blocking(move || {
                    library::media::respond(&handle, &request, |response| {
                        responder.respond(response);
                    });
                });
            },
        )
        .register_asynchronous_uri_scheme_protocol(
            book_pages::SCHEME,
            |context, request, responder| {
                // Draws pages; keep that off the UI thread.
                let handle = context.app_handle().clone();
                tauri::async_runtime::spawn_blocking(move || {
                    responder.respond(book_pages::respond(&handle, &request));
                });
            },
        )
        .register_asynchronous_uri_scheme_protocol(
            calendars::pages::SCHEME,
            |context, request, responder| {
                // As for the books.
                let handle = context.app_handle().clone();
                tauri::async_runtime::spawn_blocking(move || {
                    responder.respond(calendars::pages::respond(&handle, &request));
                });
            },
        )
        .register_asynchronous_uri_scheme_protocol(
            reviews::pages::SCHEME,
            |context, request, responder| {
                // As for the books.
                let handle = context.app_handle().clone();
                tauri::async_runtime::spawn_blocking(move || {
                    responder.respond(reviews::pages::respond(&handle, &request));
                });
            },
        )
        .on_window_event(close::on_window_event)
        .setup(|app| {
            let viewer = Arc::new(account::Viewer::new());
            let listener = Arc::new(events::EventForwarder::new(
                app.handle().clone(),
                viewer.clone(),
            ));
            let dir = data_dir(app)?;
            pictures::clear_work(&dir);
            commands::selftest_flightmap_region(&dir)?;
            commands::selftest_publish_region(&dir)?;
            book_selftest::selftest_books_region(&dir)?;
            tour_check_selftest::selftest_tour_check_region(&dir)?;
            let core = App::open(&dir.join("outdoor.sqlite"), listener.clone())?;
            selftest::quick_sync_for_selftest(&core);
            tour_check_selftest::start(&core)?;
            viewer.refresh(&core);
            let mut books = books::Books::new(&dir);
            books.claim(viewer.scope());
            app.manage(book_selftest::start(&core, &mut books)?);
            let (of_folders, folders) = library_selftest::start(&core, &books)?;
            let (of_people, people) = people_selftest::start(&core, &books)?;
            let (of_calendar, made) = calendar_selftest::start(&core, &books)?;
            let (of_review, year) = review_selftest::start(&core, &books)?;
            let (of_tours, tour_photos) = tour_photos_selftest::start(&books)?;
            app.manage(if library_selftest::is_on() {
                of_folders
            } else if people_selftest::is_on() {
                of_people
            } else if calendar_selftest::is_on() {
                of_calendar
            } else if review_selftest::is_on() {
                of_review
            } else if tour_photos_selftest::is_on() {
                of_tours
            } else {
                photo_selftest::start(&core, &books)?
            });
            app.manage(folders);
            app.manage(made);
            app.manage(year);
            app.manage(tour_photos);
            let calendars = calendars::Calendars::new(&dir, books.making().clone());
            let reviews = reviews::Reviews::new(&dir, books.making().clone());
            app.manage(books);
            app.manage(people_selftest::open_photos(&dir, &people));
            app.manage(people);
            let accounts = account::Accounts::new(viewer);
            calendars.finish_pending(&core, &accounts);
            reviews.finish_pending(&core, &accounts);
            app.manage(calendars);
            app.manage(reviews);
            app.manage(core);
            app.manage(accounts);
            // After what its thread needs: tours may be read as soon as it is there.
            app.manage(photo_labels::PhotoLabels::default());
            app.manage(build::Builds::new(&dir));
            app.manage(share::Share::default());
            app.manage(transfer::Transfer::new(dir.join("phone"), dir.join("sky")));
            app.manage(airspace::AirspaceStore::new(&dir));
            app.manage(whisper::Whisper::default());
            app.manage(publish::AppPublisher::new(publish::TauriWorker::new(
                app.handle().clone(),
            )));
            app.manage(close::Closing::default());
            app.manage(stats::Refresher::default());
            app.manage(selftest::Peer::new(dir.join("peer")));
            app.manage(selftest::TestServer::default());
            // Created here, not from the config: with a data directory override the
            // webview's files must stay out of the user's real data directory too.
            let config = app
                .config()
                .app
                .windows
                .first()
                .ok_or("no window configured")?
                .clone();
            let mut window = tauri::WebviewWindowBuilder::from_config(app.handle(), &config)?;
            if std::env::var_os(DATA_DIR_ENV).is_some() {
                window = window.data_directory(dir.join("webview"));
            }
            window.build()?;
            // After the window: opening it may take a moment (it finishes what an
            // earlier run left). It must exist whenever Base runs, also with
            // the share off, as it imports what arrived. If it cannot be made,
            // Base shows why and shares read-only.
            let receiver = app.state::<App>().receiver(ReceiverOptions {
                free_space: Arc::new(core_share::free_space),
            });
            if let Err(e) = &receiver {
                use core_app::AppListener;
                listener.on_error(&format!("tours cannot be received: {e}"));
            }
            app.state::<transfer::Transfer>().set(receiver);
            let handle = app.handle().clone();
            tauri::async_runtime::spawn_blocking(move || share::autostart(&handle));
            stats::refresh_in_background(app.handle());
            let handle = app.handle().clone();
            tauri::async_runtime::spawn_blocking(move || {
                media::forget_messages(&handle.state::<App>());
            });
            let handle = app.handle().clone();
            tauri::async_runtime::spawn_blocking(move || {
                let accounts = handle.state::<account::Accounts>();
                let photos = handle.state::<library::Photos>();
                photos.finish_pending(&handle.state::<App>(), &accounts);
                library::commands::start_by_itself(&handle);
                faces::commands::start_by_itself(&handle);
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::recording_start,
            commands::recording_pause,
            commands::recording_resume,
            commands::recording_stop,
            commands::recording_state,
            commands::recording_continue_interrupted,
            commands::recording_finish_interrupted,
            commands::tracks_list,
            commands::track_detail,
            commands::flight_ground,
            commands::track_rename,
            commands::track_delete,
            commands::track_import_gpx,
            commands::track_export_gpx,
            tours::tour_import,
            tours::track_set_activity,
            tours::track_set_section_activity,
            tours::tour_add_photos,
            tours::note_add,
            tours::media_set_text,
            tours::media_delete,
            tours::media_delete_audio,
            flights::tours_overview,
            flights::flight_add,
            flights::flight_change,
            flights::flight_set_start_value,
            flights::flight_import,
            flights::flight_export_igc,
            flights::flight_answer,
            flights::flight_choose,
            flights::flight_detach,
            flights::flight_set_times,
            flights::flight_confirm,
            stats::tour_statistics,
            stats::flight_statistics,
            stats::statistics_extent,
            stats::refresh_tour_values,
            stats::track_set_counts,
            messages::message_contacts,
            messages::message_chats,
            messages::message_list,
            messages::message_send,
            messages::message_mark_read,
            messages::message_delete,
            messages::message_clear,
            messages::message_retry,
            messages::message_unread,
            messages::message_send_picture,
            messages::message_send_photo,
            messages::message_send_point,
            messages::message_send_route,
            messages::message_send_tour,
            messages::message_fetch,
            messages::message_tour,
            messages::message_route,
            messages::message_take_over,
            messages::message_full_pictures,
            messages::message_set_full_pictures,
            live::live_positions,
            live::live_watch,
            pack::pack_overview,
            pack::add_gear,
            pack::update_gear,
            pack::delete_gear,
            pack::add_module,
            pack::update_module,
            pack::delete_module,
            pack::pack_list,
            pack::pack_set_length,
            pack::pack_set_sport,
            pack::pack_set_module,
            pack::pack_set_checked,
            pack::pack_reset_checks,
            pack::pack_remove_item,
            pack::pack_restore_item,
            pack::pack_add_item,
            pack::pack_delete_list,
            books::commands::books_overview,
            books::commands::book_check,
            books::commands::book_create,
            books::commands::book_cancel,
            books::commands::book_resume,
            books::commands::book_open,
            books::commands::book_edit,
            books::commands::book_candidates,
            books::commands::book_rewrite,
            books::commands::book_set_map,
            books::commands::book_pdf,
            books::commands::book_delete,
            books::commands::books_of_account,
            calendars::commands::calendars_overview,
            calendars::commands::calendar_check,
            calendars::commands::calendar_create,
            calendars::commands::calendar_cancel,
            calendars::commands::calendar_resume,
            calendars::commands::calendar_open,
            calendars::commands::calendar_pdf,
            calendars::commands::calendar_delete,
            calendars::commands::calendar_preset,
            calendars::commands::calendar_set_preset,
            calendars::commands::calendar_take_days,
            calendars::commands::calendar_set_days,
            calendars::commands::calendar_edit,
            calendars::commands::calendar_undo,
            calendars::commands::calendar_copy,
            calendars::commands::calendar_candidates,
            calendars::commands::calendars_of_account,
            reviews::commands::reviews_overview,
            reviews::commands::review_form,
            reviews::commands::review_set_outdoor,
            reviews::commands::review_compose,
            reviews::commands::review_open,
            reviews::commands::review_remarks,
            reviews::commands::review_day_photos,
            reviews::commands::review_edit,
            reviews::commands::review_renew,
            reviews::commands::review_create,
            reviews::commands::review_cancel,
            reviews::commands::review_resume,
            reviews::commands::review_change_list,
            reviews::commands::review_change,
            reviews::commands::review_undo,
            reviews::commands::review_copy,
            reviews::commands::review_candidates,
            reviews::commands::review_rewrite,
            reviews::commands::review_rewrite_stop,
            reviews::commands::review_pdf,
            reviews::commands::review_delete,
            reviews::commands::reviews_of_account,
            books::commands::book_models,
            books::commands::book_set_models,
            photo_labels::commands::photo_labels_start,
            photo_labels::commands::photo_labels_stop,
            photo_labels::commands::photo_labels_state,
            photo_labels::commands::library_label_state,
            photo_labels::commands::photo_label,
            photo_labels::commands::photo_find,
            library::commands::library_folders,
            library::commands::library_folder_add,
            library::commands::library_folder_move,
            library::commands::library_folder_remove,
            library::commands::library_folder_count,
            library::commands::library_read,
            library::commands::library_read_stop,
            library::commands::library_tidy,
            library::commands::library_tidy_count,
            library::commands::library_unreadable,
            library::commands::library_find,
            library::commands::library_on_tour,
            library::commands::library_photo,
            library::commands::library_show_file,
            faces::commands::faces_state,
            faces::commands::faces_model_load,
            faces::commands::faces_model_cancel,
            faces::commands::faces_set_on,
            faces::commands::faces_start,
            faces::commands::faces_stop,
            faces::people::people_overview,
            faces::people::people_name,
            faces::people::people_ignore,
            faces::people::people_answer,
            faces::people::people_take_back,
            faces::people::people_undo,
            faces::people::people_rename,
            faces::people::people_remove,
            faces::people::people_unignore,
            faces::people::people_forget_all,
            faces::people::people_count,
            faces::people::people_on_photo,
            faces::people::people_added,
            faces::add::people_add_look,
            faces::add::people_add,
            faces::add::people_add_end,
            body::body_state,
            body::body_save,
            body::body_give_password,
            tours::track_set_extra_load,
            tour_check::tours_check,
            tour_check::tours_longboard_since,
            tour_check::tours_fine,
            tour_check::tours_set_activity,
            whisper::whisper_status,
            whisper::whisper_download_model,
            whisper::whisper_cancel,
            whisper::whisper_set_language,
            whisper::selftest_model_download,
            whisper::media_transcribe,
            commands::location_start_replay,
            commands::location_start_gpsd,
            commands::location_stop,
            commands::selftest_shell,
            commands::selftest_tours,
            commands::selftest_flights,
            commands::selftest_stats,
            commands::selftest_gear,
            commands::selftest_body,
            commands::selftest_pack,
            commands::selftest_flight_file,
            commands::selftest_flightmap,
            commands::selftest_flightmap_prepare,
            commands::selftest_publish,
            commands::selftest_publish_bump,
            commands::selftest_accounts,
            close::close_watched,
            close::close_answer,
            commands::selftest_close,
            commands::selftest_close_window,
            share::share_status,
            share::share_start,
            share::share_stop,
            share::selftest_share,
            share::selftest_connections,
            share::selftest_fetch,
            share::share_set_autostart,
            airspace::airspace_overview,
            airspace::airspace_update,
            airspace::airspaces_at,
            transfer::transfer_pair_start,
            transfer::transfer_pair_close,
            transfer::transfer_pair_check,
            transfer::transfer_devices,
            transfer::transfer_device_remove,
            transfer::transfer_questions,
            transfer::transfer_answer,
            transfer::selftest_transfer,
            transfer::selftest_pair_copy,
            transfer::selftest_phone_pair,
            transfer::selftest_phone_send,
            transfer::selftest_phone_resend,
            transfer::selftest_phone_new_tours,
            transfer::selftest_phone_photos,
            transfer::selftest_phone_track,
            transfer::selftest_sky_pair,
            transfer::selftest_sky_send,
            transfer::selftest_media_readonly,
            transfer::selftest_transfer_phase,
            commands::regions_overview,
            commands::regions_set_source,
            commands::region_install,
            commands::region_cancel,
            commands::region_set_enabled,
            build::region_delete,
            build::region_build_check,
            build::region_build_plan,
            build::region_build_start,
            build::region_build_cancel,
            build::selftest_build,
            publish::publish_overview,
            publish::publish_set_target,
            publish::publish_start,
            publish::publish_cancel,
            publish::publish_remove,
            account::account_overview,
            account::account_set_server,
            account::account_sign_in,
            account::account_redeem_invite,
            account::account_unlock,
            account::account_lock,
            account::account_devices,
            account::account_remove_device,
            account::account_device_code,
            account::account_change_password,
            account::account_remove,
            sync::sync_status,
            sync::sync_now,
            sync::sync_states,
            sync::account_unsynced,
            selftest::selftest_sync,
            selftest::selftest_peer,
            selftest::selftest_hold_routes,
            selftest::selftest_pack_damage,
            selftest::selftest_messages,
            selftest::selftest_books_server,
            book_selftest::selftest_books,
            book_selftest::selftest_books_do,
            photo_selftest::selftest_photos,
            photo_selftest::selftest_photos_do,
            library_selftest::selftest_library,
            library_selftest::selftest_library_do,
            people_selftest::selftest_people,
            people_selftest::selftest_people_do,
            calendar_selftest::selftest_calendar,
            calendar_selftest::selftest_calendar_do,
            review_selftest::selftest_review,
            review_selftest::selftest_review_do,
            tour_photos_selftest::selftest_tour_photos,
            tour_photos_selftest::selftest_tour_photos_do,
            tour_check_selftest::selftest_tour_check,
            selftest::selftest_server_user,
            selftest::selftest_focus,
            selftest::selftest_lose_message_file,
            commands::search_text,
            commands::search_category,
            commands::route_start_check,
            commands::route_is_unsaved,
            commands::route_profiles,
            commands::route_plan,
            commands::route_clear,
            commands::route_new,
            commands::route_save,
            commands::route_save_new,
            commands::routes_list,
            commands::route_load,
            commands::route_planned,
            commands::route_detach,
            commands::route_loaded,
            commands::route_delete,
            commands::route_export_gpx,
            commands::selftest_route,
            commands::selftest_search,
            commands::selftest_speed,
            commands::startup_probe,
            commands::probe_enabled,
            commands::snapshot_request,
            commands::snapshot_save,
            commands::selftest_gpx,
            commands::selftest_regions,
            commands::probe_report,
            commands::ui_log,
        ])
        .build(tauri::generate_context!());
    match result {
        Ok(app) => {
            app.run(|handle, event| {
                if let tauri::RunEvent::ExitRequested { .. } = event {
                    // Tauri may leave without dropping the app: end the round here.
                    if let Some(core) = handle.try_state::<App>() {
                        core.sync_shutdown();
                    }
                    if let Some(peer) = handle.try_state::<selftest::Peer>() {
                        peer.shutdown();
                    }
                    if let Some(server) = handle.try_state::<selftest::TestServer>() {
                        server.shutdown();
                    }
                    // Not waited for: what is done of a book, a calendar or a review is
                    // kept already.
                    if let Some(books) = handle.try_state::<books::Books>() {
                        books.making().stop();
                    }
                    // Nor is the model: it may still look at a photo.
                    if let Some(labels) = handle.try_state::<photo_labels::PhotoLabels>() {
                        labels.stop();
                    }
                    // Nor are the photos being read: the next start goes on.
                    if let Some(photos) = handle.try_state::<library::Photos>() {
                        photos.stop();
                        // Nor is what looks for faces or loads the model for it.
                        photos.faces.shut_down();
                    }
                    share::stop(handle);
                    build::shutdown(handle);
                    publish::shutdown(handle);
                }
            });
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}
