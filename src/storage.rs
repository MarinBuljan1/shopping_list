use serde::Deserialize;
use web_sys::window;

use crate::date::DateValue;
use crate::model::{AppState, SCHEMA_VERSION};

const STORAGE_KEY: &str = "shopping-list-state";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StorageError {
    Unavailable,
    Read,
    Parse,
    UnsupportedSchema(u64),
    Serialize,
    Write,
}

pub fn load(today: DateValue) -> Result<AppState, StorageError> {
    let storage = window()
        .ok_or(StorageError::Unavailable)?
        .local_storage()
        .map_err(|_| StorageError::Unavailable)?
        .ok_or(StorageError::Unavailable)?;
    let serialized = storage
        .get_item(STORAGE_KEY)
        .map_err(|_| StorageError::Read)?;
    parse_saved_state(serialized.as_deref(), today)
}

/// Only an absent value starts a new list. Unreadable or unsupported values
/// must remain untouched so a failed load cannot become a destructive save.
fn parse_saved_state(serialized: Option<&str>, today: DateValue) -> Result<AppState, StorageError> {
    let Some(serialized) = serialized else {
        return Ok(AppState::default());
    };
    #[derive(Deserialize)]
    struct StoredVersion {
        schema_version: u64,
    }

    let version: StoredVersion =
        serde_json::from_str(serialized).map_err(|_| StorageError::Parse)?;
    if version.schema_version != u64::from(SCHEMA_VERSION) {
        return Err(StorageError::UnsupportedSchema(version.schema_version));
    }
    let mut state: AppState = serde_json::from_str(serialized).map_err(|_| StorageError::Parse)?;
    state.prepare_for_today(today);
    Ok(state)
}

pub fn save(state: &AppState) -> Result<(), StorageError> {
    let storage = window()
        .ok_or(StorageError::Unavailable)?
        .local_storage()
        .map_err(|_| StorageError::Unavailable)?
        .ok_or(StorageError::Unavailable)?;
    let serialized = serde_json::to_string(state).map_err(|_| StorageError::Serialize)?;
    storage
        .set_item(STORAGE_KEY, &serialized)
        .map_err(|_| StorageError::Write)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{DateMode, PlanEntry, ShopItemState};

    fn today() -> DateValue {
        DateValue::from_ymd(2026, 11, 16)
    }

    #[test]
    fn only_missing_storage_starts_an_empty_list() {
        assert_eq!(parse_saved_state(None, today()), Ok(AppState::default()));
        for serialized in ["", "not json", "null", "{}", r#"{"schema_version":1}"#] {
            assert_eq!(
                parse_saved_state(Some(serialized), today()),
                Err(StorageError::Parse)
            );
        }
    }

    #[test]
    fn rejects_unknown_versions_before_parsing_their_contents() {
        for version in [0, 2, 256] {
            let serialized = format!(r#"{{"schema_version":{version},"future_field":true}}"#);
            assert_eq!(
                parse_saved_state(Some(&serialized), today()),
                Err(StorageError::UnsupportedSchema(version))
            );
        }
    }

    #[test]
    fn loads_existing_schema_without_losing_trip_choices() {
        let state = AppState {
            next_id: 2,
            plan_entries: vec![PlanEntry::Item {
                id: 1,
                name: "Milk".to_owned(),
                needed: true,
                default_expiry_days: Some(5),
                note: "Two bottles".to_owned(),
            }],
            shop_items: vec![ShopItemState {
                item_id: 1,
                picked_up: true,
                expiry_date: Some(today().add_days(3)),
                date_mode: DateMode::Manual,
            }],
            ..AppState::default()
        };
        let serialized = serde_json::to_string(&state).unwrap();
        assert_eq!(parse_saved_state(Some(&serialized), today()), Ok(state));
    }

    #[test]
    fn prepares_default_dates_after_loading_a_supported_list() {
        let state = AppState {
            next_id: 2,
            plan_entries: vec![PlanEntry::Item {
                id: 1,
                name: "Milk".to_owned(),
                needed: true,
                default_expiry_days: Some(5),
                note: String::new(),
            }],
            ..AppState::default()
        };
        let serialized = serde_json::to_string(&state).unwrap();
        let loaded = parse_saved_state(Some(&serialized), today()).unwrap();
        assert_eq!(loaded.shop_items.len(), 1);
        assert_eq!(loaded.shop_items[0].expiry_date, Some(today().add_days(5)));
    }
}
