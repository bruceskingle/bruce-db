//! bruce-db's browser: a desktop window onto a store, read only, for looking at trial Registries and other stores.
//!
//! Three columns: the store's Sequences, grouped by Kind; the records of the one picked; and the record picked, in
//! full, with whether it checks against the Keys the store holds.

mod model;

use std::rc::Rc;

use dioxus::prelude::*;
use model::{Model, load_or_error, path_from_args, picks_from_args};

/// The window's styles, inline, so that the app needs no bundled assets and runs with `cargo run`: Bruce's Smart Home's
/// look, its colours, fonts, buttons and fields taken from its `main.css`, so that the two apps look like one family.
const CSS: &str = r#"
:root {
  --bg: #0f1116; --accent: #06b6d4; --header: #dfc289; --ok: #4caf6a; --invalid: #ad4646; --muted: #9aa6b2;
  --glass: rgba(255,255,255,0.03); --line: rgb(61, 61, 61); --field: #1a1a1f; --selected: rgb(45, 45, 60);
  color-scheme: dark;
}
*, *::before, *::after { box-sizing: border-box; }
html, body { height: 100%; }
body { margin: 0; background: var(--bg); color: #ffffff; overflow: hidden;
  font-family: Inter, system-ui, -apple-system, 'Segoe UI', Roboto, 'Helvetica Neue', Arial; font-size: 14px; }
.top { padding: 10px 16px; border-bottom: 1px solid rgba(255,255,255,0.06); display: flex; gap: 12px;
  align-items: center; }
.top .domain { color: var(--header); font-weight: 600; }
.top .totals { color: var(--muted); }
input { flex: 1; background: var(--field); color: #b0b0b0; border: 1px solid #404045; border-radius: 4px;
  padding: 8px 12px; font-family: ui-monospace, monospace; font-size: 13px; }
input:focus { background: #252530; color: #d0d0d0; border-color: #505055; outline: none; }
button { background: #2a2a2f; color: var(--accent); border: 1px solid #404045; border-radius: 4px;
  padding: 8px 20px; font-size: 14px; cursor: pointer; transition: all 0.2s ease; }
button:hover { background: #353540; color: #d0d0d0; border-color: var(--accent); }
.columns { display: grid; grid-template-columns: 320px 300px 1fr; height: calc(100vh - 57px); }
.column { overflow: auto; border-right: 1px solid rgba(255,255,255,0.06); padding: 6px 0; }
.column::-webkit-scrollbar { width: 12px; }
.column::-webkit-scrollbar-thumb { background-color: #b0b0b0; border-radius: 6px; border: 3px solid var(--bg); }
.kind { padding: 12px 16px 4px; color: var(--header); font-size: 12px; font-weight: 600; text-transform: uppercase;
  letter-spacing: 0.04em; }
.item { margin: 1px 8px; padding: 0.45rem 0.65rem; border-radius: 10px; cursor: pointer; color: var(--muted);
  transition: background 150ms; overflow-wrap: anywhere; }
.item:hover { background: var(--glass); color: #e6f6fb; }
.item.selected { background: var(--selected); color: var(--accent); }
.item .sub { color: var(--muted); font-size: 12px; margin-top: 2px; opacity: 0.8; }
.count { color: var(--muted); font-size: 12px; float: right; }
.detail { padding: 12px 20px; }
.detail h3 { color: #b0b0b0; font-size: 16px; margin: 20px 0 8px; }
.fields { display: grid; grid-template-columns: 170px 1fr; gap: 4px 12px; }
.fields .name { color: var(--header); }
.fields .value { color: #d0d0d0; font-family: ui-monospace, monospace; font-size: 13px; word-break: break-all; }
.fields + .fields { margin-top: 10px; padding-top: 10px; border-top: 1px solid var(--line); }
pre { background: var(--field); color: #d0d0d0; border: 1px solid var(--line); border-radius: 8px; padding: 10px 12px;
  font-size: 13px; overflow: auto; }
pre.raw { white-space: pre-wrap; word-break: break-all; color: #b0b0b0; }
.ok { color: var(--ok); font-weight: bold; }
.failed { color: var(--invalid); font-weight: bold; }
.error { padding: 16px; color: var(--invalid); font-weight: bold; }
.hint { padding: 16px; color: var(--muted); }
"#;

fn main() {
    let window = dioxus::desktop::tao::window::WindowBuilder::new()
        .with_title("bruce-db browser")
        .with_inner_size(dioxus::desktop::LogicalSize::new(1300, 800))
        .with_resizable(true);
    let config = dioxus::desktop::Config::new()
        .with_window(window)
        .with_disable_context_menu(!cfg!(debug_assertions));
    dioxus::LaunchBuilder::new().with_cfg(config).launch(App);
}

#[component]
fn App() -> Element {
    let initial = path_from_args()
        .map(|path| path.display().to_string())
        .unwrap_or_default();
    let mut path = use_signal(|| initial.clone());
    let mut loaded: Signal<Option<Result<Rc<Model>, String>>> =
        use_signal(|| (!initial.is_empty()).then(|| load_or_error(initial.as_ref()).map(Rc::new)));
    let (first_sequence, first_record) = picks_from_args();
    let mut sequence = use_signal(|| first_sequence);
    let mut record = use_signal(|| first_record);

    let mut open = move || {
        let text = path();
        loaded.set(Some(load_or_error(text.as_ref()).map(Rc::new)));
        sequence.set(None);
        record.set(None);
    };

    let body = match loaded() {
        None => rsx! {
            div { class: "hint", "Type the path of a trial, made by bruce-db found-registry, or of a store's directory of Domains, and press Open." }
        },
        Some(Err(error)) => rsx! {
            div { class: "error", "{error}" }
        },
        Some(Ok(model)) => rsx! {
            Columns { model: Shared(model.clone()), sequence, record }
        },
    };

    rsx! {
        style { {CSS} }
        div { class: "top",
            if let Some(Ok(model)) = loaded() {
                span { class: "domain", title: "{model.root.display()}", "Domain {model.domain}" }
                span { class: "totals", "{model.sequences.len()} Sequences, {model.keys} Keys" }
            }
            input {
                value: "{path}",
                placeholder: "/path/to/trial",
                oninput: move |event| path.set(event.value()),
                onkeydown: move |event| {
                    if event.key() == Key::Enter {
                        open();
                    }
                },
            }
            button { onclick: move |_| open(), "Open" }
        }
        {body}
    }
}

/// The store read, shared between components, equal only to itself, so that a component's props compare cheaply.
#[derive(Clone)]
struct Shared(Rc<Model>);

impl PartialEq for Shared {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

#[component]
fn Columns(model: Shared, sequence: Signal<Option<usize>>, record: Signal<Option<usize>>) -> Element {
    let model = model.0;
    let mut sequence = sequence;
    let mut record = record;
    let picked = sequence().and_then(|index| model.sequences.get(index));
    let picked_record = picked.and_then(|picked| record().and_then(|index| picked.records.get(index)));

    rsx! {
        div { class: "columns",
            div { class: "column",
                for (index , view) in model.sequences.iter().enumerate() {
                    div { key: "{view.hash_key}",
                        if index == 0 || model.sequences[index - 1].kind != view.kind {
                            div { class: "kind", "{view.kind}" }
                        }
                        div {
                        class: if sequence() == Some(index) { "item selected" } else { "item" },
                        title: "{view.hash_key}",
                        onclick: move |_| {
                            sequence.set(Some(index));
                            record.set(None);
                        },
                        span { class: "count", "{view.records.len()}" }
                        "{view.title}"
                        }
                    }
                }
            }
            div { class: "column",
                if let Some(picked) = picked {
                    for (index , view) in picked.records.iter().enumerate() {
                        div {
                            key: "{view.sort_key}",
                            class: if record() == Some(index) { "item selected" } else { "item" },
                            onclick: move |_| record.set(Some(index)),
                            if view.check.is_ok() {
                                span { class: "count ok", "✓" }
                            } else {
                                span { class: "count failed", "✗" }
                            }
                            "{view.sort_key}"
                            div { class: "sub", "{view.summary}" }
                        }
                    }
                } else {
                    div { class: "hint", "Pick a Sequence." }
                }
            }
            div { class: "column detail",
                if let Some(view) = picked_record {
                    match &view.check {
                        Ok(()) => rsx! {
                            div { class: "ok", "✓ Checks: its IDs, its Author's signature and its Notarisations" }
                        },
                        Err(error) => rsx! {
                            div { class: "failed", "✗ Fails its check: {error}" }
                        },
                    }
                    h3 { "Record" }
                    div { class: "fields",
                        for (name , value) in view.fields.iter() {
                            div { class: "name", "{name}" }
                            div { class: "value", "{value}" }
                        }
                    }
                    if !view.attestation.is_empty() {
                        h3 { "Attestation" }
                        div { class: "fields",
                            for (name , value) in view.attestation.iter() {
                                div { class: "name", "{name}" }
                                div { class: "value", "{value}" }
                            }
                        }
                    }
                    h3 { "Payload" }
                    pre { "{view.payload}" }
                    h3 { "Payload as stored" }
                    pre { class: "raw", "{view.raw_payload}" }
                    h3 { "Notarisations ({view.notarisations.len()})" }
                    for (number , notarisation) in view.notarisations.iter().enumerate() {
                        div { class: "fields", key: "{number}",
                            for (name , value) in notarisation.iter() {
                                div { class: "name", "{name}" }
                                div { class: "value", "{value}" }
                            }
                        }
                    }
                } else {
                    div { class: "hint", "Pick a record." }
                }
            }
        }
    }
}
