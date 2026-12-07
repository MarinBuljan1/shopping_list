//! Browser sharing boundary. Google tokens stay in JavaScript memory; accepted
//! list data and its synchronization baseline are persisted together before UI
//! replacement, so a reload cannot replay an old snapshot as fresh edits.
use js_sys::Function;
use serde::Deserialize;
use wasm_bindgen::{closure::Closure, prelude::wasm_bindgen, JsCast};
use yew::prelude::*;

use crate::model::{AppAction, AppState, SharedConnection, SCHEMA_VERSION};
use crate::storage;

#[wasm_bindgen(module = "/src/sharing/client.mjs")]
extern "C" {
    type SharingClient;
    #[wasm_bindgen(js_name = createSharingClient)]
    fn create_sharing_client(on_status: &Function, on_apply: &Function) -> SharingClient;
    #[wasm_bindgen(method, js_name = updateLocal)]
    fn update_local(this: &SharingClient, serialized: &str);
    #[wasm_bindgen(method)]
    fn command(this: &SharingClient, name: &str, serialized: &str);
    #[wasm_bindgen(method)]
    fn dispose(this: &SharingClient);
}

#[derive(Clone, Default, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum SharingPhase {
    #[default]
    Local,
    Connecting,
    Setup,
    SignIn,
    Approval,
    Syncing,
    Connected,
    Conflict,
    Error,
}

#[derive(Clone, Default, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum ServiceUpdatePhase {
    #[default]
    Idle,
    Preparing,
    Ready,
    Updating,
    Complete,
    Error,
}

#[derive(Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct ServiceUpdateStatus {
    pub phase: ServiceUpdatePhase,
    pub message: String,
    pub project_url: String,
}

#[derive(Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct SharingStatus {
    pub phase: SharingPhase,
    pub message: String,
    pub is_connected: bool,
    pub is_online: bool,
    pub has_pending_changes: bool,
    pub can_resume: bool,
    pub invitation: String,
    pub sheet_url: String,
    pub approval_url: String,
    pub editor_url: String,
    pub pending_invitation: String,
    pub setup_issue: String,
    pub has_backup: bool,
    pub service_update: ServiceUpdateStatus,
}

impl SharingStatus {
    pub fn blocks_editing(&self) -> bool {
        matches!(self.phase, SharingPhase::Connecting | SharingPhase::Setup)
            || matches!(
                self.service_update.phase,
                ServiceUpdatePhase::Preparing | ServiceUpdatePhase::Updating
            )
    }

    /// Compact foreground status, derived from the last sync and pending edits.
    pub fn sync_label(&self) -> Option<&'static str> {
        if !self.is_connected {
            return None;
        }
        if self.phase == SharingPhase::Conflict {
            return Some("Needs attention");
        }
        if !self.is_online {
            return Some(if self.has_pending_changes {
                "Changes waiting to sync"
            } else {
                "Offline"
            });
        }
        Some(match self.phase {
            SharingPhase::Connecting => "Connecting...",
            SharingPhase::Syncing => "Syncing...",
            _ if self.has_pending_changes => "Changes waiting to sync",
            SharingPhase::Error => "Sync paused",
            SharingPhase::Connected => "Up to date",
            _ => "Connecting...",
        })
    }
}

#[derive(Deserialize)]
struct SharedUpdate {
    state: AppState,
    connection: Option<SharedConnection>,
}

struct SharingSession {
    client: SharingClient,
    _on_status: Closure<dyn Fn(String)>,
    _on_apply: Closure<dyn Fn(String) -> bool>,
}

impl Drop for SharingSession {
    fn drop(&mut self) {
        // Suppress all pending JS callbacks before dropping the Rust closures.
        self.client.dispose();
    }
}

#[derive(Clone)]
pub struct SharingControls {
    pub status: SharingStatus,
    pub command: Callback<(String, String)>,
}

#[hook]
pub fn use_sharing(state: UseReducerHandle<AppState>) -> SharingControls {
    let status = use_state(SharingStatus::default);
    let session = use_mut_ref(|| None::<SharingSession>);
    {
        let status = status.clone();
        let state = state.clone();
        let session = session.clone();
        use_effect_with_deps(
            move |_| {
                let on_status = Closure::wrap(Box::new(move |serialized: String| {
                    let next = serde_json::from_str(&serialized).unwrap_or_else(|_| SharingStatus {
                    phase: SharingPhase::Error,
                    message: "The sharing service returned an unreadable status. Your list has been kept.".to_owned(),
                    ..SharingStatus::default()
                });
                    status.set(next);
                }) as Box<dyn Fn(String)>);
                let on_apply = Closure::wrap(Box::new(move |serialized: String| {
                    let Ok(mut update) = serde_json::from_str::<SharedUpdate>(&serialized) else {
                        return false;
                    };
                    update.state.schema_version = SCHEMA_VERSION;
                    update.state.shared_list = update.connection;
                    if storage::save(&update.state).is_err() {
                        return false;
                    }
                    state.dispatch(AppAction::ApplyShared(Box::new(update.state)));
                    true
                }) as Box<dyn Fn(String) -> bool>);
                let client = create_sharing_client(
                    on_status.as_ref().unchecked_ref(),
                    on_apply.as_ref().unchecked_ref(),
                );
                *session.borrow_mut() = Some(SharingSession {
                    client,
                    _on_status: on_status,
                    _on_apply: on_apply,
                });
                move || {
                    session.borrow_mut().take();
                }
            },
            (),
        );
    }
    {
        let session = session.clone();
        let status = status.clone();
        use_effect_with_deps(
            move |state| {
                match serde_json::to_string(&**state) {
                    Ok(serialized) => {
                        if let Some(session) = session.borrow().as_ref() {
                            session.client.update_local(&serialized);
                        }
                    }
                    Err(_) => status.set(SharingStatus {
                        phase: SharingPhase::Error,
                        message: "The local list could not be prepared for sharing.".to_owned(),
                        ..SharingStatus::default()
                    }),
                }
                || ()
            },
            state,
        );
    }
    let command = Callback::from(move |(name, payload): (String, String)| {
        if let Some(session) = session.borrow().as_ref() {
            session.client.command(&name, &payload);
        }
    });
    SharingControls {
        status: (*status).clone(),
        command,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sync_status_tracks_pending_edits_and_acknowledgements() {
        let mut status = SharingStatus::default();
        assert_eq!(status.sync_label(), None);
        status.is_connected = true;
        status.is_online = true;
        status.phase = SharingPhase::Connected;
        assert_eq!(status.sync_label(), Some("Up to date"));
        status.has_pending_changes = true;
        assert_eq!(status.sync_label(), Some("Changes waiting to sync"));
        status.phase = SharingPhase::Syncing;
        assert_eq!(status.sync_label(), Some("Syncing..."));
        status.has_pending_changes = false;
        status.phase = SharingPhase::Connected;
        assert_eq!(status.sync_label(), Some("Up to date"));
    }

    #[test]
    fn offline_and_failed_syncs_do_not_claim_the_list_is_up_to_date() {
        let mut status = SharingStatus {
            is_connected: true,
            phase: SharingPhase::Connected,
            ..SharingStatus::default()
        };
        assert_eq!(status.sync_label(), Some("Offline"));
        status.has_pending_changes = true;
        assert_eq!(status.sync_label(), Some("Changes waiting to sync"));
        status.is_online = true;
        status.phase = SharingPhase::Error;
        status.has_pending_changes = false;
        assert_eq!(status.sync_label(), Some("Sync paused"));
        status.phase = SharingPhase::Conflict;
        status.has_pending_changes = true;
        assert_eq!(status.sync_label(), Some("Needs attention"));
    }
}
