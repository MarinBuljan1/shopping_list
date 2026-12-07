use serde_json::json;
use web_sys::{HtmlDialogElement, HtmlInputElement, HtmlTextAreaElement};
use yew::prelude::*;

use crate::sharing::{ServiceUpdatePhase, ServiceUpdateStatus, SharingPhase, SharingStatus};

#[derive(Properties, PartialEq)]
pub struct SharingPanelProps {
    pub open: bool,
    pub on_close: Callback<Event>,
    pub status: SharingStatus,
    pub on_command: Callback<(String, String)>,
}

#[derive(Clone, Copy, PartialEq)]
enum SharingPage {
    Start,
    Create,
    Join,
    Update,
}

#[function_component(SharingPanel)]
pub fn sharing_panel(props: &SharingPanelProps) -> Html {
    let dialog = use_node_ref();
    let page = use_state(|| SharingPage::Start);
    let invitation = use_state(String::new);
    {
        let dialog = dialog.clone();
        use_effect_with_deps(
            move |open| {
                if let Some(dialog) = dialog.cast::<HtmlDialogElement>() {
                    if *open && !dialog.open() {
                        // Keep the panel accessible if the browser cannot open a modal.
                        if dialog.show_modal().is_err() {
                            dialog.set_open(true);
                        }
                    } else if !*open && dialog.open() {
                        dialog.close();
                    }
                }
                || ()
            },
            props.open,
        );
    }
    {
        let page = page.clone();
        let invitation = invitation.clone();
        use_effect_with_deps(
            move |pending: &String| {
                if !pending.is_empty() {
                    page.set(SharingPage::Join);
                    invitation.set(pending.clone());
                }
                || ()
            },
            props.status.pending_invitation.clone(),
        );
    }
    let close = {
        let dialog = dialog.clone();
        Callback::from(move |_| {
            if let Some(dialog) = dialog.cast::<HtmlDialogElement>() {
                dialog.close();
            }
        })
    };
    let show_join = {
        let page = page.clone();
        Callback::from(move |_| page.set(SharingPage::Join))
    };
    let create = {
        let page = page.clone();
        let command = props.on_command.clone();
        Callback::from(move |_| {
            page.set(SharingPage::Create);
            command.emit(("create".to_owned(), "{}".to_owned()));
        })
    };
    let begin_update = {
        let page = page.clone();
        let command = props.on_command.clone();
        Callback::from(move |_| {
            page.set(SharingPage::Update);
            command.emit(("prepare_update".to_owned(), "{}".to_owned()));
        })
    };
    let back = {
        let page = page.clone();
        let invitation = invitation.clone();
        let command = props.on_command.clone();
        Callback::from(move |_| {
            let command_name = if *page == SharingPage::Update {
                "cancel_update"
            } else {
                "cancel_setup"
            };
            page.set(SharingPage::Start);
            invitation.set(String::new());
            command.emit((command_name.to_owned(), "{}".to_owned()));
        })
    };
    let disconnect = {
        let page = page.clone();
        let command = props.on_command.clone();
        Callback::from(move |_| {
            page.set(SharingPage::Start);
            command.emit(("disconnect".to_owned(), "{}".to_owned()));
        })
    };
    let change_invitation = {
        let invitation = invitation.clone();
        Callback::from(move |event: InputEvent| {
            invitation.set(event.target_unchecked_into::<HtmlTextAreaElement>().value());
        })
    };
    let join = {
        let command = props.on_command.clone();
        let invitation = invitation.clone();
        Callback::from(move |_| {
            command.emit((
                "join".to_owned(),
                json!({ "invitation": *invitation }).to_string(),
            ));
        })
    };
    let busy = props.status.blocks_editing();
    let conflict = props.status.phase == SharingPhase::Conflict;
    let issue = props.status.setup_issue.as_str();
    html! {
        <dialog ref={dialog} id="sharing-dialog" class="sharing" aria-labelledby="sharing-title" onclose={props.on_close.clone()}>
            <header class="sharing__header">
                if *page == SharingPage::Update || (!props.status.is_connected && *page != SharingPage::Start) {
                    <button type="button" class="sharing__back" disabled={busy} onclick={back.clone()}>{ "Back" }</button>
                }
                <h2 id="sharing-title">{ if *page == SharingPage::Update { "Update shared list" } else if props.status.is_connected { "Shared list" } else { match *page {
                    SharingPage::Start => "Share this list",
                    SharingPage::Create => "Create shared list",
                    SharingPage::Join => "Join shared list",
                    SharingPage::Update => "Update shared list",
                } } }</h2>
                <button type="button" class="share-button" aria-label="Close sharing" onclick={close}>{ "\u{00d7}" }</button>
            </header>
            <div class="sharing__body" aria-busy={busy.to_string()}>
                if *page != SharingPage::Update && (props.status.is_connected || *page != SharingPage::Start) {
                    <p class={classes!("sharing__status", (conflict || (props.status.phase == SharingPhase::Error && !matches!(issue, "configuration" | "sign_in" | "authorization" | "api_access"))).then_some("is-error"))} role="status">
                        { if issue == "configuration" && *page == SharingPage::Create {
                            "Set up Google sign-in to create your shareable list."
                        } else if props.status.phase == SharingPhase::Local {
                            if *page == SharingPage::Create { "Sign in with Google to create your shareable list." } else { "Paste the invitation link from the list owner." }
                        } else { &props.status.message } }
                    </p>
                }
                if *page == SharingPage::Update {
                    <ServiceUpdater status={props.status.service_update.clone()} issue={props.status.setup_issue.clone()} busy={busy} on_command={props.on_command.clone()} on_done={back} />
                } else if props.status.is_connected {
                    <label for="shared-invitation">{ "Invitation link: anyone with this link can edit the list" }</label>
                    <textarea id="shared-invitation" rows="3" readonly=true value={props.status.invitation.clone()} />
                    <div class="sharing__actions">
                        <button type="button" class="button button--quiet" onclick={command_button(props.on_command.clone(), "copy_invitation", "{}")}>{ "Copy invitation" }</button>
                        <a class="button button--primary" href={props.status.sheet_url.clone()} target="_blank" rel="noopener noreferrer">{ "Open Google Sheet" }</a>
                        <button type="button" class="button button--primary" onclick={command_button(props.on_command.clone(), "sync", "{}")}>{ "Sync now" }</button>
                    </div>
                    if conflict {
                        <p>{ "Both copies changed the same details. Choose a copy to keep. Backups are saved before replacement." }</p>
                        <div class="sharing__actions">
                            <button type="button" class="button button--primary" onclick={command_button(props.on_command.clone(), "resolve", r#"{"mode":"sheet"}"#)}>{ "Keep Sheet copy" }</button>
                            <button type="button" class="button button--quiet" onclick={command_button(props.on_command.clone(), "resolve", r#"{"mode":"app"}"#)}>{ "Keep this app copy" }</button>
                        </div>
                    }
                    <details>
                        <summary>{ "More options" }</summary>
                        <button type="button" class="button button--primary" disabled={busy} onclick={begin_update}>{ "Update shared list" }</button>
                        <button type="button" class="button button--primary" onclick={disconnect}>{ "Disconnect and keep local list" }</button>
                    </details>
                } else {
                    { match *page {
                        SharingPage::Start => html! {
                            <>
                                <p>{ "Create a new shareable list via Google Sheets or sync your list to anothers." }</p>
                                <div class="sharing__actions">
                                    <button type="button" class="button button--quiet" disabled={busy} onclick={create}>{ "Create shared list" }</button>
                                    <button type="button" class="button button--primary" disabled={busy} onclick={show_join}>{ "Join shared list" }</button>
                                </div>
                            </>
                        },
                        SharingPage::Join => html! {
                            <form class="sharing__join" onsubmit={Callback::from(|event: SubmitEvent| event.prevent_default())}>
                                <label for="join-invitation">{ "Invitation link" }</label>
                                <textarea id="join-invitation" rows="3" value={(*invitation).clone()} oninput={change_invitation} disabled={busy} placeholder="Paste the invitation link from the list owner" />
                                <p>{ "Joining replaces your current list with the shared list. A backup of your current list is kept on this device." }</p>
                                <button type="button" class="button button--quiet" disabled={busy || invitation.trim().is_empty()} onclick={join}>{ "Join shared list" }</button>
                            </form>
                        },
                        SharingPage::Update => Html::default(),
                        SharingPage::Create => html! {
                            <>
                                if issue == "api_access" {
                                    <div class="sharing__help">
                                        <ol>
                                            <li>{ "Open Google Apps Script settings using the account you signed in with." }</li>
                                            <li>{ "Turn on Google Apps Script API." }</li>
                                            <li>{ "Return here and choose Try again." }</li>
                                        </ol>
                                        <a href="https://script.google.com/home/usersettings" target="_blank" rel="noopener noreferrer">{ "Open Apps Script settings" }</a>
                                    </div>
                                } else if issue == "configuration" {
                                    <GoogleSetupInstructions />
                                } else if props.status.phase == SharingPhase::Approval {
                                    <div class="sharing__help">
                                        <p>{ "Google may need you to approve the new sharing service." }</p>
                                        <ol>
                                            <li>{ "Open Google approval using the account that created the list and approve access if prompted." }</li>
                                            <li>{ "If approval is still needed, open the script editor, select authorizeSharing, click Run, and approve access." }</li>
                                            <li>{ "Return here and choose Try again." }</li>
                                        </ol>
                                        <a href={props.status.approval_url.clone()} target="_blank" rel="noopener noreferrer">{ "Open Google approval" }</a>
                                        <a href={props.status.editor_url.clone()} target="_blank" rel="noopener noreferrer">{ "Open script editor" }</a>
                                    </div>
                                }
                                <button type="button" class="button button--quiet" disabled={busy} onclick={create}>{ if busy { "Setting up sharing..." } else if props.status.phase == SharingPhase::SignIn || issue == "sign_in" { "Sign in with Google" } else { "Try again" } }</button>
                            </>
                        },
                    } }
                }

            </div>
        </dialog>
    }
}

#[derive(Properties, PartialEq)]
struct ServiceUpdaterProps {
    status: ServiceUpdateStatus,
    issue: String,
    busy: bool,
    on_command: Callback<(String, String)>,
    on_done: Callback<MouseEvent>,
}

#[function_component(ServiceUpdater)]
fn service_updater(props: &ServiceUpdaterProps) -> Html {
    let project = use_state(String::new);
    {
        let project = project.clone();
        use_effect_with_deps(
            move |saved: &String| {
                if !saved.is_empty() {
                    project.set(saved.clone());
                }
                || ()
            },
            props.status.project_url.clone(),
        );
    }
    let change_project = {
        let project = project.clone();
        Callback::from(move |event: InputEvent| {
            project.set(event.target_unchecked_into::<HtmlInputElement>().value())
        })
    };
    let update = {
        let project = project.clone();
        let command = props.on_command.clone();
        Callback::from(move |_| {
            command.emit((
                "update_service".to_owned(),
                json!({"project": *project}).to_string(),
            ))
        })
    };
    html! {
        <div class="sharing__body">
            <p role="status" class={classes!("sharing__status", (props.status.phase == ServiceUpdatePhase::Error && !matches!(props.issue.as_str(), "sign_in" | "configuration" | "api_access")).then_some("is-error"))}>{ &props.status.message }</p>
            if props.status.phase == ServiceUpdatePhase::Complete {
                <button type="button" class="button button--quiet" onclick={props.on_done.clone()}>{ "Done" }</button>
            } else {
                <p>{ "Only the list owner needs to update. Sign in with the Google account that created this list. The Sheet, its contents, and invitation links will be kept." }</p>
                <label for="update-script-project">{ "Apps Script project link" }</label>
                <input id="update-script-project" type="url" value={(*project).clone()} oninput={change_project} disabled={props.busy} placeholder="https://script.google.com/home/projects/.../edit" />
                <p>{ "For an older list, open Google Apps Script, open the matching Shopping list sharing project, and copy its address here. We will remember it on this device for future updates." }</p>
                <a href="https://script.google.com/home" target="_blank" rel="noopener noreferrer">{ "Open Google Apps Script" }</a>
                if props.issue == "configuration" {
                    <GoogleSetupInstructions />
                } else if props.issue == "api_access" {
                    <p>{ "Open Apps Script settings using the same Google account and turn on Google Apps Script API, then try again." }</p>
                    <a href="https://script.google.com/home/usersettings" target="_blank" rel="noopener noreferrer">{ "Open Apps Script settings" }</a>
                }
                <button type="button" class="button button--quiet" disabled={props.busy || project.trim().is_empty()} onclick={update}>{ if props.busy { "Preparing update..." } else { "Sign in with Google and update" } }</button>
            }
        </div>
    }
}

/// One-time app configuration is explained here so setup stays inside the dialog.
#[function_component(GoogleSetupInstructions)]
fn google_setup_instructions() -> Html {
    html! {
        <div class="sharing__help">
            <p>{ "The app owner needs to configure Google sign-in once. After that, people creating lists can sign in here." }</p>
            <ol>
                <li>{ "Open Google Cloud Console and select or create a project for this app." }</li>
                <li>{ "In APIs & Services, open Library and enable Google Sheets API and Google Apps Script API." }</li>
                <li>{ "In Google Auth platform, set up Branding and Audience. While testing, add the Google accounts that will create lists as test users." }</li>
                <li>{ "In Data Access, add these scopes:" }
                    <ul>
                        <li><code>{ "https://www.googleapis.com/auth/spreadsheets" }</code></li>
                        <li><code>{ "https://www.googleapis.com/auth/script.projects" }</code></li>
                        <li><code>{ "https://www.googleapis.com/auth/script.deployments" }</code></li>
                    </ul>
                </li>
                <li>{ "In Clients, create a Web application client. Add this app's origin to Authorized JavaScript origins, including the port for localhost, without a path." }</li>
                <li>{ "Copy the public Client ID ending in .apps.googleusercontent.com into assets/google-client.json as client_id. Use the Client ID only; keep the client secret private." }</li>
                <li>{ "Run build_and_sync.bat and publish the regenerated docs folder. Reload this app, then choose Try again." }</li>
            </ol>
            <p>{ "People joining by invitation do not need Google sign-in. Public distribution also requires Google's consent-screen publishing and verification steps for these scopes." }</p>
            <a href="https://console.cloud.google.com/" target="_blank" rel="noopener noreferrer">{ "Open Google Cloud Console" }</a>
        </div>
    }
}

fn command_button(
    command: Callback<(String, String)>,
    name: &str,
    payload: &str,
) -> Callback<MouseEvent> {
    let request = (name.to_owned(), payload.to_owned());
    Callback::from(move |_| command.emit(request.clone()))
}
