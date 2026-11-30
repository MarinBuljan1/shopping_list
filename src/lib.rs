mod components;
mod date;
mod entry_ids;
mod model;
mod outline;
mod sharing;
mod storage;
mod storage_access;

use components::{ExpiryView, PlanView, SharingPanel, ShopView};
use date::DateValue;
use gloo_timers::callback::Timeout;
use model::{AppAction, AppState};
use storage::StorageError;
use storage_access::{use_edit_access, EditAccess};
use wasm_bindgen::prelude::wasm_bindgen;
use yew::prelude::*;

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Plan,
    Shop,
    Expiry,
}

#[function_component(App)]
fn app() -> Html {
    let access = use_edit_access();
    if access == EditAccess::Granted {
        return html! { <LoadSavedList /> };
    }
    let message = match access {
        EditAccess::Waiting => "Opening your list. If it is open in another tab, close that tab to continue here. Your latest saved list will load automatically.",
        EditAccess::Unavailable => "Safe editing is unavailable in this browser. Try a current browser using the secure app address (HTTPS) or localhost. Your saved list has not been changed.",
        _ => "Unable to start a safe editing session. Reload this page to try again. Your saved list has not been changed.",
    };
    html! {
        <div class="app-shell">
            <main class="app-content">
                <div class="empty-state" role="status">
                    <h1>{ "Shopping List" }</h1>
                    <p>{ message }</p>
                </div>
            </main>
        </div>
    }
}

#[function_component(LoadSavedList)]
fn load_saved_list() -> Html {
    let loaded = use_state(|| storage::load(DateValue::today()));
    let retry = {
        let loaded = loaded.clone();
        Callback::from(move |_| loaded.set(storage::load(DateValue::today())))
    };
    match &*loaded {
        Ok(state) => html! { <ShoppingApp initial_state={state.clone()} /> },
        Err(error) => {
            let message = match error {
                StorageError::Parse => "Your saved list could not be read. It has been kept unchanged. Editing is paused to protect it.",
                StorageError::UnsupportedSchema(_) => "Your saved list uses an unsupported format. It has been kept unchanged. Try the app version that saved it.",
                _ => "Your saved list could not be accessed. Editing is paused until it can be loaded safely.",
            };
            html! {
                <div class="app-shell">
                    <main class="app-content">
                        <div class="empty-state" role="alert">
                            <h1>{ "Unable to load your list" }</h1>
                            <p>{ message }</p>
                            <button type="button" class="button button--primary" onclick={retry}>{ "Try again" }</button>
                        </div>
                    </main>
                </div>
            }
        }
    }
}

#[derive(Properties, PartialEq)]
struct ShoppingAppProps {
    initial_state: AppState,
}

#[function_component(ShoppingApp)]
fn shopping_app(props: &ShoppingAppProps) -> Html {
    let initial_state = props.initial_state.clone();
    let state = use_reducer(move || initial_state);
    let sharing = sharing::use_sharing(state.clone());
    let storage_failed = use_state(|| false);
    let active_tab = use_state(|| Tab::Plan);
    let sharing_open = use_state(|| false);
    let open_sharing = {
        let open = sharing_open.clone();
        Callback::from(move |_| open.set(true))
    };
    let close_sharing = {
        let open = sharing_open.clone();
        Callback::from(move |_| open.set(false))
    };
    {
        let open = sharing_open.clone();
        use_effect_with_deps(
            move |(pending, phase): &(String, sharing::SharingPhase)| {
                if !pending.is_empty() || *phase == sharing::SharingPhase::Conflict {
                    open.set(true);
                }
                || ()
            },
            (
                sharing.status.pending_invitation.clone(),
                sharing.status.phase.clone(),
            ),
        );
    }

    {
        let storage_failed = storage_failed.clone();
        use_effect_with_deps(
            move |state| {
                storage_failed.set(storage::save(state).is_err());
                || ()
            },
            state.clone(),
        );
    }

    let undo_id = state.undo_expiry.as_ref().map(|undo| undo.item.id);
    {
        let state = state.clone();
        use_effect_with_deps(
            move |undo_id| {
                let timeout = undo_id.map(|id| {
                    let state = state.clone();
                    Timeout::new(5_000, move || state.dispatch(AppAction::ClearUndo(id)))
                });
                move || drop(timeout)
            },
            undo_id,
        );
    }

    let set_plan = tab_callback(active_tab.clone(), Tab::Plan);
    let set_shop = tab_callback(active_tab.clone(), Tab::Shop);
    let set_expiry = tab_callback(active_tab.clone(), Tab::Expiry);
    let restore_expiry = {
        let state = state.clone();
        Callback::from(move |_| state.dispatch(AppAction::RestoreExpiry))
    };
    let needed_count = state
        .plan_entries
        .iter()
        .filter(|entry| matches!(entry, model::PlanEntry::Item { needed: true, .. }))
        .count();

    html! {
        <div class="app-shell">
            if *storage_failed {
                <div class="storage-warning" role="alert">
                    { "Changes cannot currently be saved on this device." }
                </div>
            }

            <main class="app-content">
                <SharingPanel open={*sharing_open} on_close={close_sharing} status={sharing.status.clone()} on_command={sharing.command.clone()} />
                <fieldset class="list-editing" disabled={sharing.status.blocks_editing()}>
                { match *active_tab {
                    Tab::Plan => html! { <PlanView state={state.clone()} on_share={open_sharing} sharing_open={*sharing_open} sharing_attention={matches!(sharing.status.phase, sharing::SharingPhase::Error | sharing::SharingPhase::Conflict)} /> },
                    Tab::Shop => html! { <ShopView state={state.clone()} /> },
                    Tab::Expiry => html! { <ExpiryView state={state.clone()} /> },
                } }
                </fieldset>
            </main>

            if let Some(undo) = &state.undo_expiry {
                <div class="undo-toast" role="status">
                    <span>{ format!("{} marked as used", undo.item.name) }</span>
                    <button type="button" onclick={restore_expiry}>{ "Undo" }</button>
                </div>
            }

            <nav class="tab-bar" aria-label="Shopping list sections">
                <button type="button" class={classes!((*active_tab == Tab::Plan).then_some("is-active"))} aria-current={(*active_tab == Tab::Plan).then_some("page")} onclick={set_plan}>
                    <span class="tab-bar__icon" aria-hidden="true">{ "✎" }</span>
                    <span>{ "Plan" }</span>
                </button>
                <button type="button" class={classes!((*active_tab == Tab::Shop).then_some("is-active"))} aria-current={(*active_tab == Tab::Shop).then_some("page")} onclick={set_shop}>
                    <span class="tab-bar__icon" aria-hidden="true">{ "✓" }</span>
                    <span>{ "Shop" }</span>
                    if needed_count > 0 {
                        <span class="tab-bar__badge">{ needed_count }</span>
                    }
                </button>
                <button type="button" class={classes!((*active_tab == Tab::Expiry).then_some("is-active"))} aria-current={(*active_tab == Tab::Expiry).then_some("page")} onclick={set_expiry}>
                    <span class="tab-bar__icon" aria-hidden="true">{ "◷" }</span>
                    <span>{ "Expiry" }</span>
                    if !state.expiry_items.is_empty() {
                        <span class="tab-bar__badge">{ state.expiry_items.len() }</span>
                    }
                </button>
            </nav>
        </div>
    }
}

fn tab_callback(active_tab: UseStateHandle<Tab>, tab: Tab) -> Callback<MouseEvent> {
    Callback::from(move |_| active_tab.set(tab))
}

#[wasm_bindgen(start)]
pub fn run_app() {
    yew::Renderer::<App>::new().render();
}
