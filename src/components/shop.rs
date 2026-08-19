use web_sys::HtmlInputElement;
use yew::prelude::*;

use super::date_swipe::DateSwipe;
use crate::date::DateValue;
use crate::model::{AppAction, AppState, DateMode, PlanEntry};

#[derive(Properties, PartialEq)]
pub struct ShopViewProps {
    pub state: UseReducerHandle<AppState>,
}

#[function_component(ShopView)]
pub fn shop_view(props: &ShopViewProps) -> Html {
    let expanded_note_id = use_state(|| None::<u64>);
    let today = DateValue::today();
    let picked_count = props
        .state
        .shop_items
        .iter()
        .filter(|item| item.picked_up)
        .count();
    let selected_count = props
        .state
        .plan_entries
        .iter()
        .filter(|entry| matches!(entry, PlanEntry::Item { needed: true, .. }))
        .count();
    let rows = shop_rows(props.state.clone(), today, expanded_note_id);
    let finish_shop = {
        let state = props.state.clone();
        Callback::from(move |_| state.dispatch(AppAction::FinishShop(DateValue::today())))
    };

    html! {
        <section class="view shop-view" aria-labelledby="shop-title">
            <header class="view-header">
                <div>
                    <p class="eyebrow">{ "In store" }</p>
                    <h1 id="shop-title">{ "Shop" }</h1>
                </div>
                <span class="count-badge">{ format!("{picked_count}/{selected_count}") }</span>
            </header>

            if selected_count == 0 {
                <div class="empty-state">
                    <p class="empty-state__title">{ "Nothing needed yet" }</p>
                    <p>{ "Choose items in Plan and they will appear here immediately." }</p>
                </div>
            } else {
                <div class="shop-list">{ for rows }</div>
                <p class="gesture-tip">{ "Swipe directly on an expiry date to move it by more or fewer days." }</p>
            }

            if picked_count > 0 {
                <div class="finish-bar">
                    <button type="button" class="button button--primary button--finish" onclick={finish_shop}>
                        { format!("Finish shop · {picked_count} picked up") }
                    </button>
                    if picked_count < selected_count {
                        <p>{ "Unpicked items will stay on your next list." }</p>
                    }
                </div>
            }
        </section>
    }
}

fn shop_rows(
    state: UseReducerHandle<AppState>,
    today: DateValue,
    expanded_note_id: UseStateHandle<Option<u64>>,
) -> Vec<Html> {
    let mut rows = Vec::new();
    let mut pending_heading: Option<(u64, String)> = None;

    for entry in &state.plan_entries {
        match entry {
            PlanEntry::Heading { id, name } => pending_heading = Some((*id, name.clone())),
            PlanEntry::Item {
                id,
                name,
                needed: true,
                default_expiry_days,
                note,
                ..
            } => {
                let Some(shop_item) = state.shop_item(*id) else {
                    continue;
                };
                if let Some((heading_id, heading_name)) = pending_heading.take() {
                    rows.push(html! {
                        <h2 key={heading_id} class="shop-heading">{ heading_name }</h2>
                    });
                }

                let item_id = *id;
                let on_picked_up = {
                    let state = state.clone();
                    Callback::from(move |event: Event| {
                        let input: HtmlInputElement = event.target_unchecked_into();
                        state.dispatch(AppAction::SetPickedUp {
                            id: item_id,
                            picked_up: input.checked(),
                            today: DateValue::today(),
                        });
                    })
                };
                let on_expiry_change = {
                    let state = state.clone();
                    Callback::from(move |expiry_date| {
                        state.dispatch(AppAction::SetShopExpiry {
                            id: item_id,
                            expiry_date,
                        });
                    })
                };
                let on_note = {
                    let state = state.clone();
                    Callback::from(move |event: InputEvent| {
                        let input: HtmlInputElement = event.target_unchecked_into();
                        state.dispatch(AppAction::SetNote {
                            id: item_id,
                            note: input.value(),
                        });
                    })
                };
                let displayed_expiry =
                    if !shop_item.picked_up && shop_item.date_mode == DateMode::Default {
                        default_expiry_days.map(|days| today.add_days(i32::from(days)))
                    } else {
                        shop_item.expiry_date
                    };
                let note_is_open = *expanded_note_id == Some(item_id);
                let toggle_note = {
                    let expanded_note_id = expanded_note_id.clone();
                    Callback::from(move |_| {
                        expanded_note_id.set(if *expanded_note_id == Some(item_id) {
                            None
                        } else {
                            Some(item_id)
                        });
                    })
                };
                rows.push(html! {
                    <article key={item_id} class={classes!("shop-item", shop_item.picked_up.then_some("is-picked"))}>
                        <label class="check-control check-control--shop">
                            <input type="checkbox" checked={shop_item.picked_up} onchange={on_picked_up} />
                            <span class="check-control__box" aria-hidden="true"></span>
                            <span class="sr-only">{ format!("Mark {name} as picked up") }</span>
                        </label>
                        <div class="shop-item__content">
                            <div class="shop-item__topline">
                                <p class="shop-item__name">{ name }</p>
                                <button
                                    type="button"
                                    class={classes!("note-toggle", (!note.is_empty()).then_some("has-note"))}
                                    aria-label={format!("{} note for {name}", if note_is_open { "Close" } else { "Edit" })}
                                    aria-expanded={note_is_open.to_string()}
                                    onclick={toggle_note}
                                >
                                    <span aria-hidden="true">{ "✎" }</span>
                                </button>
                            </div>
                            if note_is_open {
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
                        <DateSwipe date={displayed_expiry} {today} on_change={on_expiry_change} />
                    </article>
                });
            }
            _ => {}
        }
    }

    rows
}
