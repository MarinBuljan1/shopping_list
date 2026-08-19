use wasm_bindgen::JsCast;
use web_sys::{Element, KeyboardEvent, PointerEvent};
use yew::prelude::*;

const PIXELS_PER_DAY: f64 = 14.0;
const MAX_EXPIRY_DAYS: i32 = 3_650;

#[derive(Properties, PartialEq)]
pub struct DaysSwipeProps {
    pub days: Option<u16>,
    pub on_change: Callback<Option<u16>>,
}

struct DragOrigin {
    pointer_id: i32,
    start_y: f64,
    start_days: Option<u16>,
    last_day_delta: i32,
}

#[function_component(DaysSwipe)]
pub fn days_swipe(props: &DaysSwipeProps) -> Html {
    let drag_origin = use_mut_ref(|| None::<DragOrigin>);

    let onpointerdown = {
        let drag_origin = drag_origin.clone();
        let days = props.days;
        Callback::from(move |event: PointerEvent| {
            event.prevent_default();
            if let Some(element) = event_element(&event, ".days-swipe") {
                let _ = element.set_pointer_capture(event.pointer_id());
            }
            *drag_origin.borrow_mut() = Some(DragOrigin {
                pointer_id: event.pointer_id(),
                start_y: f64::from(event.client_y()),
                start_days: days,
                last_day_delta: 0,
            });
        })
    };

    let onpointermove = {
        let drag_origin = drag_origin.clone();
        let on_change = props.on_change.clone();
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
            on_change.emit(adjusted_days(origin.start_days, day_delta));
        })
    };

    let stop_drag = {
        let drag_origin = drag_origin.clone();
        Callback::from(move |_: PointerEvent| {
            drag_origin.borrow_mut().take();
        })
    };

    let onkeydown = {
        let on_change = props.on_change.clone();
        let days = props.days;
        Callback::from(move |event: KeyboardEvent| {
            let day_delta = match event.key().as_str() {
                "ArrowUp" => 1,
                "ArrowDown" => -1,
                _ => return,
            };
            event.prevent_default();
            on_change.emit(adjusted_days(days, day_delta));
        })
    };

    let label = props
        .days
        .map(|days| format!("{days} days"))
        .unwrap_or_else(|| "No default".to_owned());

    html! {
        <button
            type="button"
            class={classes!("days-swipe", props.days.is_none().then_some("is-empty"))}
            title="Swipe up or down to adjust the default expiry"
            aria-label={format!("Default expiry: {label}. Swipe or use arrow keys to adjust.")}
            {onkeydown}
            {onpointerdown}
            {onpointermove}
            onpointerup={stop_drag.clone()}
            onpointercancel={stop_drag}
        >
            <span>{ "Expires in" }</span>
            <strong>{ label }</strong>
            <span class="days-swipe__hint" aria-hidden="true">{ "↕" }</span>
        </button>
    }
}

fn adjusted_days(start_days: Option<u16>, day_delta: i32) -> Option<u16> {
    let starting_value = i32::from(start_days.unwrap_or(0));
    let adjusted = (starting_value + day_delta).clamp(0, MAX_EXPIRY_DAYS);
    (adjusted > 0).then_some(adjusted as u16)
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
    fn swipe_up_from_blank_starts_at_one_day() {
        assert_eq!(adjusted_days(None, 1), Some(1));
        assert_eq!(adjusted_days(None, 4), Some(4));
    }

    #[test]
    fn swipe_down_past_zero_clears_the_default() {
        assert_eq!(adjusted_days(Some(2), -1), Some(1));
        assert_eq!(adjusted_days(Some(2), -2), None);
        assert_eq!(adjusted_days(Some(2), -20), None);
    }
}
