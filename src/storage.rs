use web_sys::window;

use crate::date::DateValue;
use crate::model::{AppState, SCHEMA_VERSION};

const STORAGE_KEY: &str = "shopping-list-state";

#[derive(Debug)]
pub enum StorageError {
    Unavailable,
    Read,
    Parse,
    Serialize,
    Write,
}

pub fn load(today: DateValue) -> Result<Option<AppState>, StorageError> {
    let storage = window()
        .ok_or(StorageError::Unavailable)?
        .local_storage()
        .map_err(|_| StorageError::Unavailable)?
        .ok_or(StorageError::Unavailable)?;
    let Some(serialized) = storage
        .get_item(STORAGE_KEY)
        .map_err(|_| StorageError::Read)?
    else {
        return Ok(None);
    };
    let mut state: AppState = serde_json::from_str(&serialized).map_err(|_| StorageError::Parse)?;
    if state.schema_version != SCHEMA_VERSION {
        return Ok(None);
    }
    state.prepare_for_today(today);
    Ok(Some(state))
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
