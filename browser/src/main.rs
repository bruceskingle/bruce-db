//! bruce-db's browser: a desktop window onto a store, read only, for looking at trial Registries and other stores.
//!
//! Three columns: the store's Sequences, grouped by Kind; the records of the one picked; and the record picked, in
//! full, with whether it checks against the Keys the store holds.

mod model;

use std::rc::Rc;

use dioxus::prelude::*;
use model::{Model, load_or_error, path_from_args, picks_from_args};

/// The window's styles, inline, so that the app needs no bundled assets and runs with `cargo run`.
const CSS: &str = r#"
body { margin: 0; font-family: -apple-system, system-ui, sans-serif; font-size: 13px; color: #222; background: #fafafa; }
.top { padding: 8px 12px; border-bottom: 1px solid #ddd; display: flex; gap: 8px; align-items: center; background: #fff; }
.top input { flex: 1; padding: 4px 6px; font-family: ui-monospace, monospace; font-size: 12px; }
.top .domain { font-weight: 600; }
.columns { display: grid; grid-template-columns: 320px 300px 1fr; height: calc(100vh - 45px); }
.column { overflow: auto; border-right: 1px solid #ddd; }
.kind { padding: 6px 10px; font-weight: 600; color: #666; text-transform: uppercase; font-size: 11px; background: #f0f0f0; }
.item { padding: 6px 10px; cursor: pointer; border-bottom: 1px solid #eee; }
.item:hover { background: #eef4ff; }
.item.selected { background: #d6e6ff; }
.item .sub { color: #777; font-size: 11px; margin-top: 2px; }
.count { color: #999; font-size: 11px; float: right; }
.detail { padding: 12px 16px; }
.detail h3 { margin: 14px 0 6px; font-size: 13px; }
.fields { display: grid; grid-template-columns: 150px 1fr; gap: 3px 10px; }
.fields .name { color: #666; }
.fields .value { font-family: ui-monospace, monospace; font-size: 12px; word-break: break-all; }
pre { background: #fff; border: 1px solid #ddd; padding: 8px; font-size: 12px; overflow: auto; }
.ok { color: #1a7f37; font-weight: 600; }
.failed { color: #c0392b; font-weight: 600; }
.error { padding: 16px; color: #c0392b; }
.hint { padding: 16px; color: #777; }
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
                span { "{model.sequences.len()} Sequences, {model.keys} Keys" }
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
