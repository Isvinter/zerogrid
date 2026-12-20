//! Body data of the account for the apps: what the person entered, whether
//! it is complete and whether it goes to the other devices.
//!
//! Field for field the state of the core; the sex and the sync word are the
//! snake_case serde names of the core's enums. The `Debug` output of the
//! records shows no values: body data must not reach logs. Errors of the core
//! name the field, never the value.

use core_app::{BodyState, BodySync};
use core_track::{BodyFields, Sex};
use std::fmt;

use crate::sync::serde_name;
use crate::{CoreApp, CoreError};

/// What a person types in: the profile fields and the weight of today.
#[derive(Clone, PartialEq, uniffi::Record)]
pub struct BodyFieldsInfo {
    /// `female`, `male` or `unspecified`.
    pub sex: String,
    pub birth_year: Option<i32>,
    pub height_cm: Option<f64>,
    pub bike_kg: f64,
    pub weight_kg: Option<f64>,
}

impl fmt::Debug for BodyFieldsInfo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BodyFieldsInfo").finish_non_exhaustive()
    }
}

/// The body data as the page shows them.
#[derive(Clone, PartialEq, uniffi::Record)]
pub struct BodyInfo {
    /// `None` until something was entered.
    pub fields: Option<BodyFieldsInfo>,
    /// Birth year, height and a weight are known: energy can be estimated.
    pub complete: bool,
    /// `device_only`, `ready`, `needs_password` or `unreadable`.
    pub sync: String,
}

impl fmt::Debug for BodyInfo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BodyInfo")
            .field("sync", &self.sync)
            .finish_non_exhaustive()
    }
}

pub(crate) fn sex_name(sex: Sex) -> String {
    serde_name(serde_json::to_value(sex))
}

impl From<BodyFields> for BodyFieldsInfo {
    fn from(fields: BodyFields) -> Self {
        BodyFieldsInfo {
            sex: sex_name(fields.sex),
            birth_year: fields.birth_year,
            height_cm: fields.height_cm,
            bike_kg: fields.bike_kg,
            weight_kg: fields.weight_kg,
        }
    }
}

impl TryFrom<BodyFieldsInfo> for BodyFields {
    type Error = CoreError;

    fn try_from(info: BodyFieldsInfo) -> Result<Self, CoreError> {
        let sex = serde_json::from_value(serde_json::Value::String(info.sex)).map_err(|_| {
            CoreError::Failed {
                code: "bad_input".into(),
                message: "unknown sex".into(),
            }
        })?;
        Ok(BodyFields {
            sex,
            birth_year: info.birth_year,
            height_cm: info.height_cm,
            bike_kg: info.bike_kg,
            weight_kg: info.weight_kg,
        })
    }
}

pub(crate) fn sync_name(sync: BodySync) -> String {
    serde_name(serde_json::to_value(sync))
}

impl From<BodyState> for BodyInfo {
    fn from(state: BodyState) -> Self {
        BodyInfo {
            fields: state.fields.map(BodyFieldsInfo::from),
            complete: state.complete,
            sync: sync_name(state.sync),
        }
    }
}

#[uniffi::export]
impl CoreApp {
    /// The body data of the open account, or of the device without one.
    /// Code `body_damaged` if the stored ones cannot be read.
    pub fn body_state(&self) -> Result<BodyInfo, CoreError> {
        Ok(self.app.body_state()?.into())
    }

    /// Takes over what the person entered; a weight that differs from the
    /// one valid today becomes the entry of the day that begins at
    /// `today_start_ms` (local midnight). A value out of range:
    /// `body_birth_year`, `body_height`, `body_weight` or `body_bike`,
    /// nothing is stored. An unknown `sex`: `bad_input`.
    pub fn body_save(
        &self,
        fields: BodyFieldsInfo,
        today_start_ms: i64,
    ) -> Result<BodyInfo, CoreError> {
        let fields = BodyFields::try_from(fields)?;
        Ok(self.app.save_body(&fields, today_start_ms)?.into())
    }

    /// The password of the account for its body data, once on a device that
    /// has no key. A wrong one: `wrong_password`, nothing changes.
    pub fn body_give_password(&self, password: String) -> Result<BodyInfo, CoreError> {
        Ok(self.app.give_body_password(&password)?.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fields() -> BodyFieldsInfo {
        BodyFieldsInfo {
            sex: "female".into(),
            birth_year: Some(1990),
            height_cm: Some(168.0),
            bike_kg: 14.0,
            weight_kg: Some(64.0),
        }
    }

    #[test]
    fn debug_shows_no_values() {
        let info = BodyInfo {
            fields: Some(fields()),
            complete: true,
            sync: "ready".into(),
        };
        for text in [format!("{info:?}"), format!("{:?}", fields())] {
            for value in ["64", "168", "1990", "female"] {
                assert!(!text.contains(value), "{value} in {text}");
            }
        }
        assert!(format!("{info:?}").contains("ready"));
    }

    #[test]
    fn fields_go_there_and_back() {
        let core = BodyFields::try_from(fields()).unwrap();
        assert_eq!(core.sex, Sex::Female);
        assert_eq!(BodyFieldsInfo::from(core), fields());
    }

    #[test]
    fn sync_words_are_the_serde_names() {
        assert_eq!(sync_name(BodySync::DeviceOnly), "device_only");
        assert_eq!(sync_name(BodySync::Ready), "ready");
        assert_eq!(sync_name(BodySync::NeedsPassword), "needs_password");
        assert_eq!(sync_name(BodySync::Unreadable), "unreadable");
        assert_eq!(sex_name(Sex::Unspecified), "unspecified");
    }

    #[test]
    fn an_unknown_sex_is_bad_input() {
        let error = BodyFields::try_from(BodyFieldsInfo {
            sex: "robot".into(),
            ..fields()
        })
        .unwrap_err();
        assert_eq!(error.code(), "bad_input");
        assert!(!error.to_string().contains("robot"));
    }
}
