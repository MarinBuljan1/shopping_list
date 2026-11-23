use js_sys::Function;
use wasm_bindgen::{closure::Closure, prelude::wasm_bindgen, JsCast, JsValue};
use yew::prelude::*;

#[wasm_bindgen(module = "/src/storage_lock.mjs")]
extern "C" {
    #[wasm_bindgen(js_name = requestEditAccess)]
    fn request_edit_access(lock_name: &str, on_status: &Function) -> Function;
}

#[derive(Clone, Copy, PartialEq)]
pub enum EditAccess {
    Waiting,
    Granted,
    Unavailable,
    Failed,
}

/// The lock outlives the editor and is released when its owning hook unmounts.
/// Pending requests are cancelled before their Rust callback is dropped.
struct EditSession {
    release: Function,
    _on_status: Closure<dyn Fn(String)>,
}

impl Drop for EditSession {
    fn drop(&mut self) {
        // The JavaScript cleanup function takes no arguments and never throws.
        let _ = self.release.call0(&JsValue::NULL);
    }
}

#[hook]
pub fn use_edit_access() -> EditAccess {
    let access = use_state(|| EditAccess::Waiting);
    {
        let access = access.clone();
        use_effect_with_deps(
            move |_| {
                let on_status = Closure::wrap(Box::new(move |status: String| {
                    access.set(match status.as_str() {
                        "granted" => EditAccess::Granted,
                        "unavailable" => EditAccess::Unavailable,
                        _ => EditAccess::Failed,
                    });
                }) as Box<dyn Fn(String)>);
                let session = EditSession {
                    release: request_edit_access(
                        "shopping-list-state-editor",
                        on_status.as_ref().unchecked_ref(),
                    ),
                    _on_status: on_status,
                };
                move || drop(session)
            },
            (),
        );
    }
    *access
}
