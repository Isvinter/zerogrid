//! Tauri commands that look for tours whose pace does not fit their sport,
//! keep what the user said about them, and change the sport of many at once.
//! Each belongs to the account the page showed when it was asked for:
//! `account_changed` if another one is open by now.

use core_app::{SportsChanged, TourCheck};
use core_track::Activity;
use tauri::AppHandle;
use uuid::Uuid;

use crate::commands::blocking_job_of;
use crate::error::CommandResult;

/// Judges the pace of all tours; changes nothing.
#[tauri::command]
pub async fn tours_check(handle: AppHandle, account: Option<Uuid>) -> CommandResult<TourCheck> {
    blocking_job_of(handle, account, |app| app.check_tours()).await
}

/// `day`: that of the first longboard tour, "2026-06-01"; `None`: there is none.
#[tauri::command]
pub async fn tours_longboard_since(
    handle: AppHandle,
    day: Option<String>,
    account: Option<Uuid>,
) -> CommandResult<()> {
    blocking_job_of(handle, account, move |app| {
        app.set_longboard_since(day.as_deref())
    })
    .await
}

/// "Stimmt so": these tours are no suspects any more.
#[tauri::command]
pub async fn tours_fine(
    handle: AppHandle,
    ids: Vec<Uuid>,
    account: Option<Uuid>,
) -> CommandResult<()> {
    blocking_job_of(handle, account, move |app| app.tour_is_fine(&ids)).await
}

/// Changes the sport of whole tours; the background refresh then brings back
/// their terrain values, once for all of them.
#[tauri::command]
pub async fn tours_set_activity(
    handle: AppHandle,
    ids: Vec<Uuid>,
    activity: Activity,
    account: Option<Uuid>,
) -> CommandResult<SportsChanged> {
    let done = blocking_job_of(handle.clone(), account, move |app| {
        app.set_tours_activity(&ids, activity)
    })
    .await?;
    crate::stats::refresh_in_background(&handle);
    Ok(done)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use core_app::{App, AppError};
    use serde_json::json;

    use super::*;
    use crate::account::tests::{ALEX, with_account};
    use crate::account::{Accounts, Viewer, run_job_of};

    /// A hike of two points.
    const HIKE: &str = r#"<gpx version="1.1"><trk><type>hiking</type><trkseg>
<trkpt lat="47.1" lon="11.1"><time>2024-07-01T08:00:00Z</time></trkpt>
<trkpt lat="47.2" lon="11.2"><time>2024-07-01T18:00:00Z</time></trkpt>
</trkseg></trk></gpx>"#;

    #[test]
    fn nothing_is_changed_for_an_account_that_is_not_open() {
        let (app, dir) = with_account("tour-check", "correct horse battery");
        let viewer = Arc::new(Viewer::new());
        let accounts = Accounts::new(viewer.clone());
        app.unlock(ALEX, "correct horse battery").unwrap();
        viewer.refresh(&app);
        let tour = app.import_gpx(HIKE, None).unwrap()[0].id;
        let change = |app: &App| app.set_tours_activity(&[tour], Activity::Longboard);
        let since = |app: &App| app.set_longboard_since(Some("2026-06-01"));
        let fine = |app: &App| app.tour_is_fine(&[tour]);
        fn code<T>(result: CommandResult<T>) -> Option<&'static str> {
            result.err().map(|e| e.code)
        }

        for other in [None, Some(Uuid::from_u128(7))] {
            let refused = [
                code(run_job_of(&accounts, &app, other, change)),
                code(run_job_of(&accounts, &app, other, since)),
                code(run_job_of(&accounts, &app, other, fine)),
                code(run_job_of(&accounts, &app, other, App::check_tours)),
            ];
            assert_eq!(refused, [Some("account_changed"); 4]);
        }
        let sport = || app.track_detail(tour).unwrap().record.activity;
        assert_eq!(sport(), Activity::Hike);
        assert_eq!(app.check_tours().unwrap().longboard_since, None);

        let done = run_job_of(&accounts, &app, Some(ALEX), change).unwrap();
        assert_eq!(done.changed, [tour]);
        assert_eq!(sport(), Activity::Longboard);

        app.lock().unwrap();
        viewer.refresh(&app);
        let refused = code(run_job_of(&accounts, &app, Some(ALEX), change));
        assert_eq!(refused, Some("account_changed"));
        drop(app);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_flight_is_no_sport_to_choose() {
        let (app, dir) = with_account("tour-check-flight", "correct horse battery");
        app.unlock(ALEX, "correct horse battery").unwrap();
        let error: AppError = app.set_tours_activity(&[], Activity::Flight).unwrap_err();
        let error = crate::error::CommandError::from(error);
        assert_eq!(error.code, "flight_activity");
        drop(app);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The names `api.ts` reads.
    #[test]
    fn the_page_knows_the_names() {
        let suspect = core_app::Suspect {
            id: Uuid::nil(),
            hint: core_track::Hint::PartlyCar,
            activity: Activity::SkiTour,
            distance_m: 17.0,
            median_kmh: 3.0,
            car_m: 4.0,
        };
        let check = TourCheck {
            suspects: vec![suspect],
            longboard_since: Some("2026-06-01".into()),
            checked: 2,
            waiting: 1,
        };
        assert_eq!(
            serde_json::to_value(check).unwrap(),
            json!({
                "suspects": [{
                    "id": Uuid::nil(), "hint": "partly_car", "activity": "ski_tour",
                    "distance_m": 17.0, "median_kmh": 3.0, "car_m": 4.0,
                }],
                "longboard_since": "2026-06-01", "checked": 2, "waiting": 1,
            })
        );
        let done = SportsChanged {
            changed: vec![Uuid::nil()],
            failed: 2,
        };
        let names = json!({ "changed": [Uuid::nil()], "failed": 2 });
        assert_eq!(serde_json::to_value(done).unwrap(), names);
    }
}
