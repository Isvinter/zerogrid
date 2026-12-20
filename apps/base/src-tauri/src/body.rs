//! Tauri commands of the body data for the energy estimate. The checks live in
//! the core; the page passes its input on. Neither the fields nor the
//! password is logged or part of an error. The core tells the listener when
//! the data changed, which becomes the event [`CHANGED_EVENT`].

use core_app::{App, AppError, BodyState};
use core_track::BodyFields;
use tauri::AppHandle;

use crate::commands::{blocking, blocking_job};
use crate::error::CommandResult;

/// The body data changed here, after the password was given, or in a sync
/// round: the pages read them and the open tour again.
pub const CHANGED_EVENT: &str = "body:changed";

fn save(app: &App, fields: &BodyFields, today_start_ms: i64) -> Result<BodyState, AppError> {
    app.save_body(fields, today_start_ms)
}

#[tauri::command]
pub async fn body_state(handle: AppHandle) -> CommandResult<BodyState> {
    blocking(handle, |app| app.body_state()).await
}

/// `today_start_ms`: local midnight of today, the day a changed weight is
/// valid from.
#[tauri::command]
pub async fn body_save(
    handle: AppHandle,
    fields: BodyFields,
    today_start_ms: i64,
) -> CommandResult<BodyState> {
    blocking_job(handle, move |app| save(app, &fields, today_start_ms)).await
}

/// The password of the account, once, for the key of the body data on this
/// device.
#[tauri::command]
pub async fn body_give_password(handle: AppHandle, password: String) -> CommandResult<BodyState> {
    blocking_job(handle, move |app| app.give_body_password(&password)).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::CommandError;

    fn fields(height_cm: f64) -> BodyFields {
        BodyFields {
            sex: core_track::Sex::Female,
            birth_year: Some(1990),
            height_cm: Some(height_cm),
            bike_kg: 14.0,
            weight_kg: Some(65.0),
        }
    }

    #[test]
    fn body_save_refuses_a_height_of_30() {
        use crate::account::tests::{ALEX, with_account};
        let (app, dir) = with_account("body-height", "correct horse battery");
        app.unlock(ALEX, "correct horse battery").unwrap();

        let error = CommandError::from(save(&app, &fields(30.0), 0).unwrap_err());

        assert_eq!(error.code, "body_height");
        assert!(!error.message.contains("30"), "{}", error.message);
        assert!(app.body_state().unwrap().fields.is_none());
        drop(app);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn body_save_returns_the_state() {
        use crate::account::tests::{ALEX, with_account};
        let (app, dir) = with_account("body-save", "correct horse battery");
        app.unlock(ALEX, "correct horse battery").unwrap();

        let state = save(&app, &fields(170.0), 0).unwrap();

        assert!(state.complete);
        assert_eq!(state, app.body_state().unwrap());
        drop(app);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
