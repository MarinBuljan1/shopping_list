use std::cell::RefCell;
use std::rc::Rc;

use wasm_bindgen::JsCast;
use web_sys::{window, Element, HtmlInputElement, KeyboardEvent, PointerEvent};
use yew::prelude::*;

use crate::date::DateValue;
use crate::model::{AppAction, AppState, EntryId, MovePlacement, PlanEntry};

#[derive(Properties, PartialEq)]
pub struct PlanViewProps {
    pub state: UseReducerHandle<AppState>,
}

#[function_component(PlanView)]
pub fn plan_view(props: &PlanViewProps) -> Html {
    let new_entry_name = use_state(String::new);
    let dragged_id = use_mut_ref(|| None::<EntryId>);
    let today = DateValue::today();

    let on_new_entry_input = {
        let new_entry_name = new_entry_name.clone();
        Callback::from(move |event: InputEvent| {
            let input: HtmlInputElement = event.target_unchecked_into();
            new_entry_name.set(input.value());
        })
    };

    let add_item = {
        let state = props.state.clone();
        let new_entry_name = new_entry_name.clone();
        Callback::from(move |_: MouseEvent| {
            state.dispatch(AppAction::AddItem((*new_entry_name).clone()));
            new_entry_name.set(String::new());
        })
    };
    let add_heading = {
        let state = props.state.clone();
        let new_entry_name = new_entry_name.clone();
        Callback::from(move |_: MouseEvent| {
            state.dispatch(AppAction::AddHeading((*new_entry_name).clone()));
            new_entry_name.set(String::new());
        })
    };
    let on_new_entry_keydown = {
        let state = props.state.clone();
        let new_entry_name = new_entry_name.clone();
        Callback::from(move |event: KeyboardEvent| {
            if event.key() == "Enter" {
                event.prevent_default();
                state.dispatch(AppAction::AddItem((*new_entry_name).clone()));
                new_entry_name.set(String::new());
            }
        })
    };

    let on_drag_move = {
        let state = props.state.clone();
        let dragged_id = dragged_id.clone();
        Callback::from(move |event: PointerEvent| {
            let Some(dragged_id) = *dragged_id.borrow() else {
                return;
            };
            event.prevent_default();
            let Some(document) = window().and_then(|window| window.document()) else {
                return;
            };
            let Some(target) =
                document.element_from_point(event.client_x() as f32, event.client_y() as f32)
            else {
                return;
            };
            let Ok(Some(row)) = target.closest("[data-entry-id]") else {
                return;
            };
            let Some(target_id) = row
                .get_attribute("data-entry-id")
                .and_then(|value| value.parse::<EntryId>().ok())
            else {
                return;
            };
            if target_id == dragged_id {
                return;
            }
            let bounds = row.get_bounding_client_rect();
            let placement = if f64::from(event.client_y()) < bounds.top() + bounds.height() / 2.0 {
                MovePlacement::Before
            } else {
                MovePlacement::After
            };
            state.dispatch(AppAction::MoveEntry {
                dragged_id,
                target_id,
                placement,
            });
        })
    };

    let stop_drag = {
        let dragged_id = dragged_id.clone();
        Callback::from(move |event: PointerEvent| {
            *dragged_id.borrow_mut() = None;
            if let Some(element) = current_element(&event) {
                if element.has_pointer_capture(event.pointer_id()) {
                    let _ = element.release_pointer_capture(event.pointer_id());
                }
            }
        })
    };

    html! {
        <section class="view plan-view" aria-labelledby="plan-title">
            <header class="view-header">
                <div>
                    <p class="eyebrow">{ "Next shop" }</p>
                    <h1 id="plan-title">{ "Plan" }</h1>
                </div>
                <span class="count-badge">
                    { props.state.plan_entries.iter().filter(|entry| matches!(entry, PlanEntry::Item { needed: true, .. })).count() }
                </span>
            </header>

            <div class="add-entry-card">
                <label class="sr-only" for="new-entry">{ "New item or heading name" }</label>
                <input
                    id="new-entry"
                    type="text"
                    value={(*new_entry_name).clone()}
                    placeholder="Add milk, pharmacy…"
                    autocomplete="off"
                    oninput={on_new_entry_input}
                    onkeydown={on_new_entry_keydown}
                />
                <div class="add-entry-actions">
                    <button type="button" class="button button--primary" onclick={add_item}>{ "Add item" }</button>
                    <button type="button" class="button button--quiet" onclick={add_heading}>{ "Add heading" }</button>
                </div>
            </div>

            if props.state.plan_entries.is_empty() {
                <div class="empty-state">
                    <p class="empty-state__title">{ "Build your reusable list" }</p>
                    <p>{ "Add items you buy regularly, then group them with headings for shops or aisles." }</p>
                </div>
            } else {
                <div class="plan-list">
                    { for props.state.plan_entries.iter().map(|entry| render_entry(entry, props.state.clone(), today, dragged_id.clone(), on_drag_move.clone(), stop_drag.clone())) }
                </div>
                <p class="gesture-tip">{ "Hold a drag handle and move it to reorder items or headings." }</p>
            }
        </section>
    }
}

fn render_entry(
    entry: &PlanEntry,
    state: UseReducerHandle<AppState>,
    today: DateValue,
    dragged_id: Rc<RefCell<Option<EntryId>>>,
    on_drag_move: Callback<PointerEvent>,
    stop_drag: Callback<PointerEvent>,
) -> Html {
    let id = entry.id();
    let on_drag_start = {
        let dragged_id = dragged_id.clone();
        Callback::from(move |event: PointerEvent| {
            event.prevent_default();
            let Some(element) = current_element(&event) else {
                return;
            };
            if element.set_pointer_capture(event.pointer_id()).is_ok() {
                *dragged_id.borrow_mut() = Some(id);
            }
        })
    };
    let on_drag_keydown = {
        let state = state.clone();
        Callback::from(move |event: KeyboardEvent| {
            let Some(current_index) = state.plan_entries.iter().position(|entry| entry.id() == id)
            else {
                return;
            };
            let (target_index, placement) = match event.key().as_str() {
                "ArrowUp" if current_index > 0 => (current_index - 1, MovePlacement::Before),
                "ArrowDown" if current_index + 1 < state.plan_entries.len() => {
                    (current_index + 1, MovePlacement::After)
                }
                _ => return,
            };
            event.prevent_default();
            state.dispatch(AppAction::MoveEntry {
                dragged_id: id,
                target_id: state.plan_entries[target_index].id(),
                placement,
            });
        })
    };
    let drag_handle = html! {
        <button
            type="button"
            class="drag-handle"
            aria-label="Drag to reorder, or use the arrow keys"
            onkeydown={on_drag_keydown}
            onpointerdown={on_drag_start}
            onpointermove={on_drag_move}
            onpointerup={stop_drag.clone()}
            onpointercancel={stop_drag}
        >
            <span aria-hidden="true">{ "⠿" }</span>
        </button>
    };
    let on_delete = {
        let state = state.clone();
        Callback::from(move |_| state.dispatch(AppAction::DeleteEntry(id)))
    };

    match entry {
        PlanEntry::Heading { name, .. } => {
            let on_name = rename_callback(state, id);
            html! {
                <div key={id} class="plan-entry heading-entry" data-entry-id={id.to_string()}>
                    { drag_handle }
                    <input class="heading-input" value={name.clone()} aria-label="Heading name" oninput={on_name} />
                    <button type="button" class="icon-button" aria-label="Delete heading" onclick={on_delete}>{ "×" }</button>
                </div>
            }
        }
        PlanEntry::Item {
            name,
            needed,
            default_expiry_days,
            note,
            ..
        } => {
            let on_name = rename_callback(state.clone(), id);
            let on_needed = {
                let state = state.clone();
                Callback::from(move |event: Event| {
                    let input: HtmlInputElement = event.target_unchecked_into();
                    state.dispatch(AppAction::SetNeeded {
                        id,
                        needed: input.checked(),
                        today,
                    });
                })
            };
            let on_expiry = {
                let state = state.clone();
                Callback::from(move |event: InputEvent| {
                    let input: HtmlInputElement = event.target_unchecked_into();
                    let days = input.value().parse::<u16>().ok();
                    state.dispatch(AppAction::SetDefaultExpiry { id, days, today });
                })
            };
            let on_note = {
                let state = state.clone();
                Callback::from(move |event: InputEvent| {
                    let input: HtmlInputElement = event.target_unchecked_into();
                    state.dispatch(AppAction::SetNote {
                        id,
                        note: input.value(),
                    });
                })
            };
            html! {
                <article key={id} class={classes!("plan-entry", "item-entry", needed.then_some("is-needed"))} data-entry-id={id.to_string()}>
                    { drag_handle }
                    <label class="check-control check-control--plan">
                        <input type="checkbox" checked={*needed} onchange={on_needed} />
                        <span class="check-control__box" aria-hidden="true"></span>
                        <span class="sr-only">{ format!("Include {name} in next shop") }</span>
                    </label>
                    <div class="item-entry__content">
                        <input class="item-name-input" value={name.clone()} aria-label="Item name" oninput={on_name} />
                        <div class="item-meta">
                            <label class="expiry-preset">
                                <span>{ "Expires in" }</span>
                                <input
                                    type="number"
                                    min="0"
                                    inputmode="numeric"
                                    value={default_expiry_days.map(|days| days.to_string()).unwrap_or_default()}
                                    placeholder="—"
                                    aria-label={format!("Default expiry days for {name}")}
                                    oninput={on_expiry}
                                />
                                <span>{ "days" }</span>
                            </label>
                        </div>
                        if *needed {
                            <input
                                class="shop-note-input"
                                type="text"
                                value={note.clone()}
                                placeholder="Note for this shop"
                                aria-label={format!("Shop note for {name}")}
                                oninput={on_note}
                            />
                        }
                    </div>
                    <button type="button" class="icon-button" aria-label={format!("Delete {name}")} onclick={on_delete}>{ "×" }</button>
                </article>
            }
        }
    }
}

fn rename_callback(state: UseReducerHandle<AppState>, id: EntryId) -> Callback<InputEvent> {
    Callback::from(move |event: InputEvent| {
        let input: HtmlInputElement = event.target_unchecked_into();
        state.dispatch(AppAction::RenameEntry {
            id,
            name: input.value(),
        });
    })
}

fn current_element(event: &PointerEvent) -> Option<Element> {
    event.current_target()?.dyn_into::<Element>().ok()
}
