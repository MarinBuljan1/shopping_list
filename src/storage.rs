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
    if !matches!(version.schema_version, 1..=3) {
        return Err(StorageError::UnsupportedSchema(version.schema_version));
    }
    let mut state: AppState = serde_json::from_str(serialized).map_err(|_| StorageError::Parse)?;
    // Version 1 headings were all top-level and expanded. Serde supplies those
    // defaults. Version 3 adds optional shared-list metadata. Keep all existing
    // IDs, notes, shopping choices, and expiry records intact.
    state.schema_version = SCHEMA_VERSION;
    crate::outline::normalize_levels(&mut state.plan_entries);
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
        for version in [0, 4, 256] {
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
                revealed_in_plan: false,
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
                revealed_in_plan: false,
            }],
            ..AppState::default()
        };
        let serialized = serde_json::to_string(&state).unwrap();
        let loaded = parse_saved_state(Some(&serialized), today()).unwrap();
        assert_eq!(loaded.shop_items.len(), 1);
        assert_eq!(loaded.shop_items[0].expiry_date, Some(today().add_days(5)));
    }

    #[test]
    fn migrates_version_one_headings_without_changing_saved_list_contents() {
        let serialized = r#"{
            "schema_version": 1,
            "next_id": 4,
            "plan_entries": [
                {"Heading":{"id":1,"name":"Groceries"}},
                {"Item":{"id":2,"name":"Milk","needed":true,"default_expiry_days":5,"note":"Two bottles"}}
            ],
            "shop_items": [{"item_id":2,"picked_up":true,"expiry_date":20778,"date_mode":"Manual"}],
            "expiry_items": [{"id":3,"name":"Bread","expiry_date":20779}]
        }"#;
        let old: AppState = serde_json::from_str(serialized).unwrap();
        let loaded = parse_saved_state(Some(serialized), today()).unwrap();
        assert_eq!(loaded.schema_version, SCHEMA_VERSION);
        assert_eq!(loaded.next_id, old.next_id);
        assert_eq!(loaded.plan_entries, old.plan_entries);
        assert_eq!(loaded.shop_items, old.shop_items);
        assert_eq!(loaded.expiry_items, old.expiry_items);
        assert!(matches!(
            &loaded.plan_entries[0],
            PlanEntry::Heading {
                level: 0,
                collapsed_plan: false,
                collapsed_shop: false,
                ..
            }
        ));
    }

    #[test]
    fn current_schema_round_trips_nested_headings_and_separate_collapse_states() {
        let state = AppState {
            next_id: 3,
            plan_entries: vec![
                PlanEntry::Heading {
                    id: 1,
                    name: "Groceries".to_owned(),
                    level: 0,
                    collapsed_plan: true,
                    collapsed_shop: false,
                    revealed_in_plan: false,
                },
                PlanEntry::Heading {
                    id: 2,
                    name: "Dairy".to_owned(),
                    level: 1,
                    collapsed_plan: false,
                    collapsed_shop: true,
                    revealed_in_plan: false,
                },
            ],
            ..AppState::default()
        };
        let serialized = serde_json::to_string(&state).unwrap();
        assert_eq!(parse_saved_state(Some(&serialized), today()), Ok(state));
    }

    #[test]
    fn version_two_lists_migrate_without_enabling_sharing() {
        let serialized = r#"{"schema_version":2,"next_id":2,"plan_entries":[{"Item":{"id":1,"name":"Milk","needed":false,"default_expiry_days":null,"note":"Keep this"}}],"shop_items":[],"expiry_items":[]}"#;
        let loaded = parse_saved_state(Some(serialized), today()).unwrap();
        assert_eq!(loaded.schema_version, SCHEMA_VERSION);
        assert_eq!(loaded.shared_list, None);
        assert!(
            matches!(&loaded.plan_entries[0], PlanEntry::Item { id: 1, note, .. } if note == "Keep this")
        );
    }

    #[test]
    fn shared_baseline_and_unsynced_edits_round_trip_in_the_same_saved_value() {
        let state = AppState {
            next_id: 2,
            plan_entries: vec![PlanEntry::Item {
                id: 1,
                name: "Milk".to_owned(),
                needed: false,
                default_expiry_days: None,
                note: "Unsynced change".to_owned(),
                revealed_in_plan: false,
            }],
            shared_list: Some(crate::model::SharedConnection {
                invitation: "test invitation".to_owned(),
                base: serde_json::json!({"schema_version":2,"plan_entries":[]}),
            }),
            ..AppState::default()
        };
        let serialized = serde_json::to_string(&state).unwrap();
        assert_eq!(parse_saved_state(Some(&serialized), today()), Ok(state));
    }

    #[test]
    fn temporary_plan_reveals_do_not_change_the_persistent_schema() {
        let mut state = AppState {
            next_id: 3,
            plan_entries: vec![
                PlanEntry::Heading {
                    id: 1,
                    name: "Groceries".to_owned(),
                    level: 0,
                    collapsed_plan: true,
                    collapsed_shop: false,
                    revealed_in_plan: false,
                },
                PlanEntry::Item {
                    id: 2,
                    name: "Milk".to_owned(),
                    needed: false,
                    default_expiry_days: None,
                    note: "Two bottles".to_owned(),
                    revealed_in_plan: false,
                },
            ],
            ..AppState::default()
        };
        crate::outline::reveal_entry(&mut state.plan_entries, 2);
        assert_eq!(
            crate::outline::visible_rows(&state.plan_entries, crate::outline::ListSection::Plan)
                .len(),
            2
        );
        let serialized = serde_json::to_string(&state).unwrap();
        assert!(!serialized.contains("revealed_in_plan"));
        let loaded = parse_saved_state(Some(&serialized), today()).unwrap();
        assert_eq!(loaded.schema_version, SCHEMA_VERSION);
        assert_eq!(
            crate::outline::visible_rows(&loaded.plan_entries, crate::outline::ListSection::Plan)
                .len(),
            1
        );
        assert!(
            matches!(&loaded.plan_entries[1], PlanEntry::Item { note, .. } if note == "Two bottles")
        );
    }
}
