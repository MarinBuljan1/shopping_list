use std::cell::RefCell;
use std::rc::Rc;

use gloo_timers::callback::Interval;
use wasm_bindgen::JsCast;
use web_sys::{
    window, Element, HtmlInputElement, HtmlTextAreaElement, KeyboardEvent, PointerEvent,
};
use yew::prelude::*;

use super::days_swipe::DaysSwipe;
use crate::date::DateValue;
use crate::model::{AppAction, AppState, EntryId, MovePlacement, PlanEntry};
use crate::outline::{self, HeadingShift, ListSection, OutlineRow};
use crate::sharing::{SharingPhase, SharingStatus};

const AUTO_SCROLL_INTERVAL_MS: u32 = 32;
const AUTO_SCROLL_EDGE_PX: f64 = 84.0;
const BOTTOM_NAV_HEIGHT_PX: f64 = 76.0;
const MIN_SCROLL_SPEED_PX: f64 = 3.0;
const MAX_SCROLL_SPEED_PX: f64 = 16.0;
const HEADING_INDENT_DRAG_PX: f64 = 28.0;

#[derive(Clone, Copy, PartialEq)]
enum DragAxis {
    Horizontal,
    Vertical,
}

struct DragOrigin {
    id: EntryId,
    pointer_id: i32,
    start: PointerPosition,
    is_heading: bool,
    axis: Option<DragAxis>,
    horizontal_step: i32,
}

#[derive(Properties, PartialEq)]
pub struct PlanViewProps {
    pub on_share: Callback<MouseEvent>,
    pub sharing_open: bool,
    pub sharing_status: SharingStatus,
    pub state: UseReducerHandle<AppState>,
}

#[derive(Clone, Copy, PartialEq)]
enum PlanEditor {
    Note(EntryId),
    Expiry(EntryId),
}

#[derive(Clone, Copy)]
struct PointerPosition {
    x: f64,
    y: f64,
}

#[derive(Clone)]
struct DragSession {
    origin: Rc<RefCell<Option<DragOrigin>>>,
    pointer: Rc<RefCell<Option<PointerPosition>>>,
    last_move: Rc<RefCell<Option<(EntryId, MovePlacement)>>>,
    auto_scroll: Rc<RefCell<Option<Interval>>>,
    visible_id: UseStateHandle<Option<EntryId>>,
}

#[function_component(PlanView)]
pub fn plan_view(props: &PlanViewProps) -> Html {
    let new_entry_name = use_state(String::new);
    let open_editor = use_state(|| None::<PlanEditor>);
    let drag_session = DragSession {
        origin: use_mut_ref(|| None::<DragOrigin>),
        pointer: use_mut_ref(|| None::<PointerPosition>),
        last_move: use_mut_ref(|| None::<(EntryId, MovePlacement)>),
        auto_scroll: use_mut_ref(|| None::<Interval>),
        visible_id: use_state(|| None::<EntryId>),
    };
    {
        let auto_scroll = drag_session.auto_scroll.clone();
        use_effect_with_deps(
            move |_| {
                move || {
                    auto_scroll.borrow_mut().take();
                }
            },
            (),
        );
    }
    let today = DateValue::today();
    let rows = outline::visible_rows(&props.state.plan_entries, ListSection::Plan);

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
        let drag_session = drag_session.clone();
        Callback::from(move |event: PointerEvent| {
            let mut origin_ref = drag_session.origin.borrow_mut();
            let Some(origin) = origin_ref.as_mut() else {
                return;
            };
            if origin.pointer_id != event.pointer_id() {
                return;
            }
            event.prevent_default();
            let pointer = PointerPosition {
                x: f64::from(event.client_x()),
                y: f64::from(event.client_y()),
            };
            *drag_session.pointer.borrow_mut() = Some(pointer);
            let dx = pointer.x - origin.start.x;
            let dy = pointer.y - origin.start.y;
            if origin.axis.is_none() && dx.abs().max(dy.abs()) >= 8.0 {
                origin.axis = Some(if origin.is_heading && dx.abs() > dy.abs() {
                    DragAxis::Horizontal
                } else {
                    DragAxis::Vertical
                });
            }
            if origin.axis == Some(DragAxis::Horizontal) {
                let step = (dx / HEADING_INDENT_DRAG_PX).trunc() as i32;
                while origin.horizontal_step != step {
                    let direction = if step > origin.horizontal_step {
                        origin.horizontal_step += 1;
                        HeadingShift::Indent
                    } else {
                        origin.horizontal_step -= 1;
                        HeadingShift::Outdent
                    };
                    state.dispatch(AppAction::ShiftHeading {
                        id: origin.id,
                        direction,
                    });
                }
                return;
            }
            if origin.axis != Some(DragAxis::Vertical) {
                return;
            }
            let dragged_id = origin.id;
            drop(origin_ref);
            reorder_entry_at_pointer(&state, &drag_session, dragged_id, pointer);
        })
    };

    let stop_drag = {
        let drag_session = drag_session.clone();
        Callback::from(move |event: PointerEvent| {
            if drag_session
                .origin
                .borrow()
                .as_ref()
                .is_none_or(|origin| origin.pointer_id != event.pointer_id())
            {
                return;
            }
            drag_session.origin.borrow_mut().take();
            drag_session.pointer.borrow_mut().take();
            drag_session.last_move.borrow_mut().take();
            drag_session.auto_scroll.borrow_mut().take();
            drag_session.visible_id.set(None);
            if let Some(element) = event_element(&event, ".plan-list") {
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
                    <div class="plan-title">
                        <h1 id="plan-title">{ "Plan" }</h1>
                        <div class="sharing-control">
                        <button type="button" class={classes!("share-button", matches!(props.sharing_status.phase, SharingPhase::Error | SharingPhase::Conflict).then_some("needs-attention"))} aria-label="Share list" title="Share list" aria-haspopup="dialog" aria-controls="sharing-dialog" aria-expanded={props.sharing_open.to_string()} onclick={props.on_share.clone()}>
                            <svg width="22" height="22" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" aria-hidden="true">
                                <path d="M8 10.5l8-5M8 13.5l8 5" />
                                <circle cx="5" cy="12" r="3" /><circle cx="19" cy="4" r="3" /><circle cx="19" cy="20" r="3" />
                            </svg>
                        </button>
                        if let Some(label) = props.sharing_status.sync_label() {
                            <span class={classes!("sync-status", (props.sharing_status.has_pending_changes || !props.sharing_status.is_online || matches!(props.sharing_status.phase, SharingPhase::Error | SharingPhase::Conflict)).then_some("needs-attention"))} role="status" aria-live="polite" aria-atomic="true" title={props.sharing_status.message.clone()}>{ label }</span>
                        }
                        </div>
                    </div>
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
                <div class="plan-list" onpointermove={on_drag_move}
                    onpointerup={stop_drag.clone()} onpointercancel={stop_drag.clone()}
                    onlostpointercapture={stop_drag}>
                    { for rows.iter().map(|row| render_entry(
                        row,
                        props.state.clone(),
                        today,
                        drag_session.clone(),
                        open_editor.clone(),
                    )) }
                </div>
                <p class="gesture-tip">{ "Drag up/down between visible rows. Folded headings carry their contents; moved items stay visible until you toggle their section. Drag headings left/right to change level. Arrow keys work too." }</p>
            }
        </section>
    }
}

fn render_entry(
    row: &OutlineRow,
    state: UseReducerHandle<AppState>,
    today: DateValue,
    drag_session: DragSession,
    open_editor: UseStateHandle<Option<PlanEditor>>,
) -> Html {
    let entry = &state.plan_entries[row.index];
    let id = entry.id();
    let is_heading = matches!(entry, PlanEntry::Heading { .. });
    let level_class = format!("outline-level-{}", row.level);
    let is_dragging = *drag_session.visible_id == Some(id);
    let on_drag_start = {
        let state = state.clone();
        let drag_session = drag_session.clone();
        Callback::from(move |event: PointerEvent| {
            if event.button() != 0 || drag_session.origin.borrow().is_some() {
                return;
            }
            event.prevent_default();
            let pointer = PointerPosition {
                x: f64::from(event.client_x()),
                y: f64::from(event.client_y()),
            };
            *drag_session.origin.borrow_mut() = Some(DragOrigin {
                id,
                pointer_id: event.pointer_id(),
                start: pointer,
                is_heading,
                axis: None,
                horizontal_step: 0,
            });
            *drag_session.pointer.borrow_mut() = Some(pointer);
            drag_session.last_move.borrow_mut().take();
            drag_session.visible_id.set(Some(id));
            // Capture on the stable list, not on a row that moves in the DOM.
            if let Some(element) = event_element(&event, ".plan-list") {
                let _ = element.set_pointer_capture(event.pointer_id());
            }

            drag_session.auto_scroll.borrow_mut().take();
            let interval_session = drag_session.clone();
            let interval_state = state.clone();
            *drag_session.auto_scroll.borrow_mut() =
                Some(Interval::new(AUTO_SCROLL_INTERVAL_MS, move || {
                    let origin = interval_session.origin.borrow();
                    let Some(origin) = origin.as_ref() else {
                        return;
                    };
                    if origin.axis != Some(DragAxis::Vertical) {
                        return;
                    }
                    let active_id = origin.id;
                    let Some(pointer) = *interval_session.pointer.borrow() else {
                        return;
                    };
                    if scroll_near_viewport_edge(pointer.y) {
                        reorder_entry_at_pointer(
                            &interval_state,
                            &interval_session,
                            active_id,
                            pointer,
                        );
                    }
                }));
        })
    };
    let on_drag_keydown = {
        let state = state.clone();
        Callback::from(move |event: KeyboardEvent| {
            if is_heading && matches!(event.key().as_str(), "ArrowLeft" | "ArrowRight") {
                event.prevent_default();
                state.dispatch(AppAction::ShiftHeading {
                    id,
                    direction: if event.key() == "ArrowRight" {
                        HeadingShift::Indent
                    } else {
                        HeadingShift::Outdent
                    },
                });
                return;
            }
            let Some(current_index) = state.plan_entries.iter().position(|entry| entry.id() == id)
            else {
                return;
            };
            let rows = outline::visible_rows(&state.plan_entries, ListSection::Plan);
            let moving = outline::moving_rows(&state.plan_entries, current_index, &rows);
            let target = match event.key().as_str() {
                "ArrowUp" => rows
                    .iter()
                    .rev()
                    .find(|row| row.index < current_index)
                    .map(|row| (row.index, MovePlacement::Before)),
                "ArrowDown" => rows
                    .iter()
                    .find(|row| row.index > current_index && !moving.contains(&row.index))
                    .map(|row| (row.index, MovePlacement::After)),
                _ => return,
            };
            let Some((target_index, placement)) = target else {
                return;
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
            aria-label={if is_heading { "Drag up or down to reposition this heading, left or right to change heading level, or use arrow keys" } else { "Drag to reorder, or use up and down arrow keys" }}
            onkeydown={on_drag_keydown}
            onpointerdown={on_drag_start}
        >
            <span aria-hidden="true">{ "⠿" }</span>
        </button>
    };
    let on_delete = {
        let state = state.clone();
        Callback::from(move |_| state.dispatch(AppAction::DeleteEntry(id)))
    };

    match entry {
        PlanEntry::Heading {
            name,
            collapsed_plan,
            level,
            ..
        } => {
            let on_name = rename_input_callback(state.clone(), id);
            let toggle_heading = {
                let state = state.clone();
                Callback::from(move |_| {
                    state.dispatch(AppAction::ToggleHeading {
                        id,
                        section: ListSection::Plan,
                    })
                })
            };
            html! {
                <div key={id} class={classes!("plan-entry", "heading-entry", level_class, is_dragging.then_some("is-dragging"))} data-entry-id={id.to_string()}>
                    { drag_handle }
                    <button type="button" class="heading-toggle" aria-expanded={(!collapsed_plan).to_string()} aria-label={format!("{} {name}", if *collapsed_plan { "Expand" } else { "Collapse" })} onclick={toggle_heading}>
                        <span aria-hidden="true">{ if *collapsed_plan { "▸" } else { "▾" } }</span>
                    </button>
                    <input class="heading-input" value={name.clone()} aria-label={format!("Level {} heading name", level + 1)} oninput={on_name} />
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
            let on_name = rename_textarea_callback(state.clone(), id);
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
                Callback::from(move |days| {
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
            let note_editor = PlanEditor::Note(id);
            let expiry_editor = PlanEditor::Expiry(id);
            let note_is_open = *open_editor == Some(note_editor);
            let expiry_is_open = *open_editor == Some(expiry_editor);
            let toggle_note = editor_toggle(open_editor.clone(), note_editor);
            let toggle_expiry = editor_toggle(open_editor.clone(), expiry_editor);

            html! {
                <article
                    key={id}
                    class={classes!(
                        "plan-entry",
                        "item-entry",
                        level_class,
                        needed.then_some("is-needed"),
                        is_dragging.then_some("is-dragging"),
                    )}
                    data-entry-id={id.to_string()}
                >
                    { drag_handle }
                    <label class="check-control check-control--plan">
                        <input type="checkbox" checked={*needed} onchange={on_needed} />
                        <span class="check-control__box" aria-hidden="true"></span>
                        <span class="sr-only">{ format!("Include {name} in next shop") }</span>
                    </label>
                    <div class="item-entry__content">
                        <textarea
                            class="item-name-input"
                            rows="1"
                            value={name.clone()}
                            aria-label="Item name"
                            oninput={on_name}
                        ></textarea>
                        if *needed && note_is_open {
                            <input
                                class="shop-note-input"
                                type="text"
                                value={note.clone()}
                                placeholder="Note for this shop"
                                aria-label={format!("Shop note for {name}")}
                                oninput={on_note}
                            />
                        }
                        if expiry_is_open {
                            <DaysSwipe days={*default_expiry_days} on_change={on_expiry} />
                        }
                    </div>
                    <button
                        type="button"
                        class={classes!("item-action", "expiry-toggle", default_expiry_days.is_some().then_some("has-value"))}
                        aria-label={format!("{} default expiry for {name}", if expiry_is_open { "Close" } else { "Edit" })}
                        aria-expanded={expiry_is_open.to_string()}
                        onclick={toggle_expiry}
                    >
                        <span aria-hidden="true">{ "◷" }</span>
                    </button>
                    if *needed {
                        <button
                            type="button"
                            class={classes!("item-action", "note-toggle", (!note.is_empty()).then_some("has-value"))}
                            aria-label={format!("{} note for {name}", if note_is_open { "Close" } else { "Edit" })}
                            aria-expanded={note_is_open.to_string()}
                            onclick={toggle_note}
                        >
                            <span aria-hidden="true">{ "✎" }</span>
                        </button>
                    } else {
                        <span class="item-action-spacer"></span>
                    }
                    <button type="button" class="icon-button" aria-label={format!("Delete {name}")} onclick={on_delete}>{ "×" }</button>
                </article>
            }
        }
    }
}

fn editor_toggle(
    open_editor: UseStateHandle<Option<PlanEditor>>,
    editor: PlanEditor,
) -> Callback<MouseEvent> {
    Callback::from(move |_| {
        open_editor.set(if *open_editor == Some(editor) {
            None
        } else {
            Some(editor)
        });
    })
}

fn rename_input_callback(state: UseReducerHandle<AppState>, id: EntryId) -> Callback<InputEvent> {
    Callback::from(move |event: InputEvent| {
        let input: HtmlInputElement = event.target_unchecked_into();
        state.dispatch(AppAction::RenameEntry {
            id,
            name: input.value(),
        });
    })
}

fn rename_textarea_callback(
    state: UseReducerHandle<AppState>,
    id: EntryId,
) -> Callback<InputEvent> {
    Callback::from(move |event: InputEvent| {
        let input: HtmlTextAreaElement = event.target_unchecked_into();
        state.dispatch(AppAction::RenameEntry {
            id,
            name: input.value(),
        });
    })
}

fn reorder_entry_at_pointer(
    state: &UseReducerHandle<AppState>,
    drag_session: &DragSession,
    dragged_id: EntryId,
    pointer: PointerPosition,
) {
    let Some(document) = window().and_then(|window| window.document()) else {
        return;
    };
    let Some(target) = document.element_from_point(pointer.x as f32, pointer.y as f32) else {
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
        drag_session.last_move.borrow_mut().take();
        return;
    }

    let bounds = row.get_bounding_client_rect();
    let placement = if pointer.y < bounds.top() + bounds.height() / 2.0 {
        MovePlacement::Before
    } else {
        MovePlacement::After
    };
    if *drag_session.last_move.borrow() == Some((target_id, placement)) {
        return;
    }
    *drag_session.last_move.borrow_mut() = Some((target_id, placement));
    state.dispatch(AppAction::MoveEntry {
        dragged_id,
        target_id,
        placement,
    });
}

fn scroll_near_viewport_edge(pointer_y: f64) -> bool {
    let Some(window) = window() else {
        return false;
    };
    let Some(viewport_height) = window
        .inner_height()
        .ok()
        .and_then(|height| height.as_f64())
    else {
        return false;
    };
    let Some(scroll_delta) = scroll_delta_for_pointer(pointer_y, viewport_height) else {
        return false;
    };

    window.scroll_by_with_x_and_y(0.0, scroll_delta);
    true
}

fn scroll_delta_for_pointer(pointer_y: f64, viewport_height: f64) -> Option<f64> {
    let bottom_edge = viewport_height - BOTTOM_NAV_HEIGHT_PX;
    if pointer_y < AUTO_SCROLL_EDGE_PX {
        let intensity = (1.0 - pointer_y / AUTO_SCROLL_EDGE_PX).clamp(0.0, 1.0);
        Some(-(MIN_SCROLL_SPEED_PX + (MAX_SCROLL_SPEED_PX - MIN_SCROLL_SPEED_PX) * intensity))
    } else if pointer_y > bottom_edge - AUTO_SCROLL_EDGE_PX {
        let intensity = ((pointer_y - (bottom_edge - AUTO_SCROLL_EDGE_PX)) / AUTO_SCROLL_EDGE_PX)
            .clamp(0.0, 1.0);
        Some(MIN_SCROLL_SPEED_PX + (MAX_SCROLL_SPEED_PX - MIN_SCROLL_SPEED_PX) * intensity)
    } else {
        None
    }
}

fn event_element(event: &PointerEvent, selector: &str) -> Option<Element> {
    event
        .target()?
        .dyn_into::<Element>()
        .ok()?
        .closest(selector)
        .ok()?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_scrolls_only_near_viewport_edges() {
        assert!(scroll_delta_for_pointer(40.0, 800.0).is_some_and(|speed| speed < 0.0));
        assert_eq!(scroll_delta_for_pointer(300.0, 800.0), None);
        assert!(scroll_delta_for_pointer(700.0, 800.0).is_some_and(|speed| speed > 0.0));
    }

    #[test]
    fn auto_scroll_accelerates_toward_the_edge() {
        let near_top = scroll_delta_for_pointer(70.0, 800.0)
            .unwrap_or_default()
            .abs();
        let at_top = scroll_delta_for_pointer(0.0, 800.0)
            .unwrap_or_default()
            .abs();
        assert!(at_top > near_top);
    }
}
