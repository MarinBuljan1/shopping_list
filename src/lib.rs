mod components;
mod date;
mod model;
mod storage;

use components::{ExpiryView, PlanView, ShopView};
use date::DateValue;
use gloo_timers::callback::Timeout;
use model::{AppAction, AppState};
use wasm_bindgen::prelude::wasm_bindgen;
use yew::prelude::*;

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Plan,
    Shop,
    Expiry,
}

struct InitialLoad {
    state: AppState,
    failed: bool,
}

#[function_component(App)]
fn app() -> Html {
    let initial_load = use_memo(
        |_| match storage::load(DateValue::today()) {
            Ok(state) => InitialLoad {
                state: state.unwrap_or_default(),
                failed: false,
            },
            Err(_) => InitialLoad {
                state: AppState::default(),
                failed: true,
            },
        },
        (),
    );
    let initial_state = initial_load.state.clone();
    let state = use_reducer(move || initial_state);
    let storage_failed = use_state(|| initial_load.failed);
    let active_tab = use_state(|| Tab::Plan);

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
                { match *active_tab {
                    Tab::Plan => html! { <PlanView state={state.clone()} /> },
                    Tab::Shop => html! { <ShopView state={state.clone()} /> },
                    Tab::Expiry => html! { <ExpiryView state={state.clone()} /> },
                } }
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
