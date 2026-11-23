use web_sys::{HtmlInputElement, HtmlTextAreaElement};
use yew::prelude::*;

use super::date_swipe::DateSwipe;
use crate::date::DateValue;
use crate::model::{AppAction, AppState, DateMode, EntryId, PlanEntry};
use crate::outline::{self, ListSection};

#[derive(Properties, PartialEq)]
pub struct ShopViewProps {
    pub state: UseReducerHandle<AppState>,
}

#[function_component(ShopView)]
pub fn shop_view(props: &ShopViewProps) -> Html {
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
    let rows = outline::visible_rows(&props.state.plan_entries, ListSection::Shop);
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
                <div class="shop-list">
                    { for rows.iter().map(|row| {
                        let entry = &props.state.plan_entries[row.index];
                        match entry {
                            PlanEntry::Heading { id, name, collapsed_shop, level, .. } => {
                                let id = *id;
                                let state = props.state.clone();
                                let toggle = Callback::from(move |_| state.dispatch(AppAction::ToggleHeading { id, section: ListSection::Shop }));
                                html! {
                                    <div key={id} class={classes!("shop-heading", format!("outline-level-{level}"))} role="heading" aria-level={(level + 2).to_string()}>
                                        <button type="button" class="shop-heading__toggle" aria-expanded={(!collapsed_shop).to_string()} aria-label={format!("{} {name}", if *collapsed_shop { "Expand" } else { "Collapse" })} onclick={toggle}>
                                            <span aria-hidden="true">{ if *collapsed_shop { "▸" } else { "▾" } }</span>
                                            <span>{ name }</span>
                                        </button>
                                    </div>
                                }
                            }
                            PlanEntry::Item { id, .. } => html! {
                                <ShopItem key={*id} id={*id} level={row.level} state={props.state.clone()} {today} />
                            },
                        }
                    }) }
                </div>
                <p class="gesture-tip">{ "Swipe up/down on an expiry date to change it. Untick a purchased item to edit its details." }</p>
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

#[derive(Properties, PartialEq)]
struct ShopItemProps {
    id: EntryId,
    level: u8,
    state: UseReducerHandle<AppState>,
    today: DateValue,
}

#[function_component(ShopItem)]
fn shop_item(props: &ShopItemProps) -> Html {
    // None follows the note contents, so all existing notes open automatically.
    // An explicit toggle overrides that default for this mounted item only.
    let note_visibility = use_state(|| None::<bool>);
    let Some(PlanEntry::Item {
        name,
        note,
        default_expiry_days,
        ..
    }) = props
        .state
        .plan_entries
        .iter()
        .find(|entry| entry.id() == props.id)
    else {
        return Html::default();
    };
    let Some(shop_item) = props.state.shop_item(props.id) else {
        return Html::default();
    };
    let item_id = props.id;
    let on_picked_up = {
        let state = props.state.clone();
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
        let state = props.state.clone();
        Callback::from(move |expiry_date| {
            state.dispatch(AppAction::SetShopExpiry {
                id: item_id,
                expiry_date,
            })
        })
    };
    let on_note = {
        let state = props.state.clone();
        Callback::from(move |event: InputEvent| {
            let input: HtmlTextAreaElement = event.target_unchecked_into();
            state.dispatch(AppAction::SetNote {
                id: item_id,
                note: input.value(),
            });
        })
    };
    let displayed_expiry = if !shop_item.picked_up && shop_item.date_mode == DateMode::Default {
        default_expiry_days.map(|days| props.today.add_days(i32::from(days)))
    } else {
        shop_item.expiry_date
    };
    let note_is_open = note_visibility.unwrap_or(!note.trim().is_empty());
    let toggle_note = {
        let note_visibility = note_visibility.clone();
        Callback::from(move |_| note_visibility.set(Some(!note_is_open)))
    };

    html! {
        <article class={classes!("shop-item", format!("outline-level-{}", props.level), shop_item.picked_up.then_some("is-picked"))}>
            <label class="check-control check-control--shop">
                <input type="checkbox" checked={shop_item.picked_up} onchange={on_picked_up} />
                <span class="check-control__box" aria-hidden="true"></span>
                <span class="sr-only">{ format!("Mark {name} as {}", if shop_item.picked_up { "not picked up" } else { "picked up" }) }</span>
            </label>
            <div class="shop-item__content">
                <div class="shop-item__topline">
                    <p class="shop-item__name">{ name }</p>
                    if !shop_item.picked_up {
                        <button type="button" class={classes!("note-toggle", (!note.is_empty()).then_some("has-note"))}
                            aria-label={format!("{} note for {name}", if note_is_open { "Close" } else { "Edit" })}
                            aria-expanded={note_is_open.to_string()} onclick={toggle_note}>
                            <span aria-hidden="true">{ "✎" }</span>
                        </button>
                    }
                </div>
                if !shop_item.picked_up && note_is_open {
                    <textarea class="shop-note-input" rows="2" value={note.clone()} placeholder="Note for this shop"
                        aria-label={format!("Shop note for {name}")} oninput={on_note}></textarea>
                }
            </div>
            if !shop_item.picked_up {
                <DateSwipe date={displayed_expiry} today={props.today} on_change={on_expiry_change} />
            }
        </article>
    }
}
