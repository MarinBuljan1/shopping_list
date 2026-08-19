use yew::prelude::*;

use super::date_swipe::DateSwipe;
use crate::date::DateValue;
use crate::model::{AppAction, AppState};

#[derive(Properties, PartialEq)]
pub struct ExpiryViewProps {
    pub state: UseReducerHandle<AppState>,
}

#[function_component(ExpiryView)]
pub fn expiry_view(props: &ExpiryViewProps) -> Html {
    let today = DateValue::today();
    let mut expiry_items: Vec<_> = props.state.expiry_items.iter().collect();
    expiry_items.sort_by_key(|item| (item.expiry_date, item.name.to_lowercase()));

    html! {
        <section class="view expiry-view" aria-labelledby="expiry-title">
            <header class="view-header">
                <div>
                    <p class="eyebrow">{ "Use it in time" }</p>
                    <h1 id="expiry-title">{ "Expiry" }</h1>
                </div>
                <span class="count-badge">{ expiry_items.len() }</span>
            </header>

            if expiry_items.is_empty() {
                <div class="empty-state">
                    <p class="empty-state__title">{ "Nothing to track" }</p>
                    <p>{ "Purchased items with an expiry date will appear here after you finish shopping." }</p>
                </div>
            } else {
                <div class="expiry-list">
                    { for expiry_items.into_iter().map(|item| {
                        let item_id = item.id;
                        let on_used = {
                            let state = props.state.clone();
                            Callback::from(move |_| state.dispatch(AppAction::UseExpiry(item_id)))
                        };
                        let on_date_change = {
                            let state = props.state.clone();
                            Callback::from(move |date: Option<DateValue>| {
                                if let Some(expiry_date) = date {
                                    state.dispatch(AppAction::SetTrackedExpiry { id: item_id, expiry_date });
                                }
                            })
                        };
                        let days_remaining = item.expiry_date.days_since(today);
                        html! {
                            <article key={item.id} class={classes!("expiry-item", urgency_class(days_remaining))}>
                                <button type="button" class="used-button" aria-label={format!("Mark {} as used", item.name)} onclick={on_used}>
                                    <span class="used-button__box" aria-hidden="true"></span>
                                </button>
                                <div class="expiry-item__content">
                                    <p class="expiry-item__name">{ &item.name }</p>
                                    <p class="expiry-item__status">{ remaining_label(days_remaining) }</p>
                                </div>
                                <DateSwipe date={Some(item.expiry_date)} {today} on_change={on_date_change} allow_past={true} />
                            </article>
                        }
                    }) }
                </div>
            }
        </section>
    }
}

fn remaining_label(days_remaining: i32) -> String {
    match days_remaining {
        i32::MIN..=-2 => format!("Expired {} days ago", -days_remaining),
        -1 => "Expired yesterday".to_owned(),
        0 => "Expires today".to_owned(),
        1 => "Expires tomorrow".to_owned(),
        days => format!("{days} days left"),
    }
}

fn urgency_class(days_remaining: i32) -> &'static str {
    match days_remaining {
        ..=-1 => "is-expired",
        0..=2 => "is-urgent",
        3..=7 => "is-soon",
        _ => "is-fresh",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_expiry_urgency_in_plain_language() {
        assert_eq!(remaining_label(-2), "Expired 2 days ago");
        assert_eq!(remaining_label(0), "Expires today");
        assert_eq!(remaining_label(1), "Expires tomorrow");
        assert_eq!(remaining_label(5), "5 days left");
    }
}
