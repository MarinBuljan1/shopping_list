use wasm_bindgen::JsCast;
use web_sys::{Element, KeyboardEvent, PointerEvent};
use yew::prelude::*;

use crate::date::DateValue;

const PIXELS_PER_DAY: f64 = 18.0;

#[derive(Properties, PartialEq)]
pub struct DateSwipeProps {
    pub date: Option<DateValue>,
    pub today: DateValue,
    pub on_change: Callback<Option<DateValue>>,
    #[prop_or(false)]
    pub allow_past: bool,
}

struct DragOrigin {
    pointer_id: i32,
    start_y: f64,
    start_date: Option<DateValue>,
    last_day_delta: i32,
}

#[function_component(DateSwipe)]
pub fn date_swipe(props: &DateSwipeProps) -> Html {
    let drag_origin = use_mut_ref(|| None::<DragOrigin>);

    let onpointerdown = {
        let drag_origin = drag_origin.clone();
        let date = props.date;
        Callback::from(move |event: PointerEvent| {
            event.prevent_default();
            let Some(element) = current_element(&event) else {
                return;
            };
            if element.set_pointer_capture(event.pointer_id()).is_err() {
                return;
            }
            *drag_origin.borrow_mut() = Some(DragOrigin {
                pointer_id: event.pointer_id(),
                start_y: f64::from(event.client_y()),
                start_date: date,
                last_day_delta: 0,
            });
        })
    };

    let onpointermove = {
        let drag_origin = drag_origin.clone();
        let on_change = props.on_change.clone();
        let today = props.today;
        let allow_past = props.allow_past;
        Callback::from(move |event: PointerEvent| {
            let mut drag = drag_origin.borrow_mut();
            let Some(origin) = drag.as_mut() else {
                return;
            };
            if event.pointer_id() != origin.pointer_id {
                return;
            }
            event.prevent_default();
            let day_delta =
                ((origin.start_y - f64::from(event.client_y())) / PIXELS_PER_DAY).round() as i32;
            if day_delta == origin.last_day_delta {
                return;
            }
            origin.last_day_delta = day_delta;
            let next_date = adjusted_date(origin.start_date, today, day_delta, allow_past);
            on_change.emit(next_date);
        })
    };

    let stop_drag = {
        let drag_origin = drag_origin.clone();
        Callback::from(move |event: PointerEvent| {
            if let Some(origin) = drag_origin.borrow_mut().take() {
                if let Some(element) = current_element(&event) {
                    if element.has_pointer_capture(origin.pointer_id) {
                        let _ = element.release_pointer_capture(origin.pointer_id);
                    }
                }
            }
        })
    };

    let label = props
        .date
        .map(DateValue::format)
        .unwrap_or_else(|| "No expiry".to_owned());
    let class = classes!("date-swipe", props.date.is_none().then_some("is-empty"));
    let onkeydown = {
        let on_change = props.on_change.clone();
        let date = props.date;
        let today = props.today;
        let allow_past = props.allow_past;
        Callback::from(move |event: KeyboardEvent| {
            let day_delta = match event.key().as_str() {
                "ArrowUp" => 1,
                "ArrowDown" => -1,
                _ => return,
            };
            event.prevent_default();
            let next_date = match (date, day_delta) {
                (None, 1) => Some(today),
                (None, _) => None,
                (Some(date), delta) => {
                    let adjusted = date.add_days(delta);
                    (allow_past || adjusted >= today).then_some(adjusted)
                }
            };
            on_change.emit(next_date);
        })
    };

    html! {
        <button
            type="button"
            {class}
            title="Swipe up or down to adjust the expiry date"
            aria-label={format!("Expiry date: {label}. Swipe or use arrow keys to adjust.")}
            {onkeydown}
            {onpointerdown}
            {onpointermove}
            onpointerup={stop_drag.clone()}
            onpointercancel={stop_drag}
        >
            <span class="date-swipe__value">{ label }</span>
            <span class="date-swipe__hint" aria-hidden="true">{ "↕" }</span>
        </button>
    }
}

fn adjusted_date(
    start_date: Option<DateValue>,
    today: DateValue,
    day_delta: i32,
    allow_past: bool,
) -> Option<DateValue> {
    let next_date = match start_date {
        Some(date) => date.add_days(day_delta),
        None if day_delta > 0 => today.add_days(day_delta - 1),
        None => return None,
    };

    if !allow_past && next_date < today {
        None
    } else {
        Some(next_date)
    }
}

fn current_element(event: &PointerEvent) -> Option<Element> {
    event.current_target()?.dyn_into::<Element>().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upward_swipe_from_blank_starts_at_today() {
        let today = DateValue::from_ymd(2026, 8, 19);
        assert_eq!(adjusted_date(None, today, 1, false), Some(today));
        assert_eq!(
            adjusted_date(None, today, 3, false),
            Some(today.add_days(2))
        );
    }

    #[test]
    fn shopping_date_clears_when_dragged_before_today() {
        let today = DateValue::from_ymd(2026, 8, 19);
        assert_eq!(adjusted_date(Some(today), today, -1, false), None);
        assert_eq!(
            adjusted_date(Some(today), today, -1, true),
            Some(today.add_days(-1))
        );
    }
}
