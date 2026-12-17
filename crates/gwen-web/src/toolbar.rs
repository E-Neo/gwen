//! Top toolbar, shape picker, image input, toast, and presentation mode.

use base64::Engine as _;
use gwen_editor_core::Action;
use leptos::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;
use web_sys::{Blob, HtmlInputElement, PointerEvent};

use crate::api;
use crate::state::{
    ActionOpts, PresentationState, Sheet, Ui, apply_action, element_by_id, history_action,
    reload_from_disk,
};

const SHAPE_LIBRARY: &[(&str, &str, f64, f64, &str)] = &[
    (
        "rect",
        "Rectangle",
        2.0,
        1.35,
        r##"<rect x="4" y="5" width="32" height="18" rx="2"/>"##,
    ),
    (
        "roundRect",
        "Rounded",
        2.0,
        1.35,
        r##"<rect x="4" y="5" width="32" height="18" rx="7"/>"##,
    ),
    (
        "ellipse",
        "Ellipse",
        2.0,
        1.35,
        r##"<ellipse cx="20" cy="14" rx="16" ry="9"/>"##,
    ),
    (
        "triangle",
        "Triangle",
        2.0,
        1.35,
        r##"<polygon points="20,4 36,24 4,24"/>"##,
    ),
    (
        "diamond",
        "Diamond",
        2.0,
        1.35,
        r##"<polygon points="20,3 36,14 20,25 4,14"/>"##,
    ),
    (
        "pentagon",
        "Pentagon",
        2.0,
        1.35,
        r##"<polygon points="20,3 36,12 30,25 10,25 4,12"/>"##,
    ),
    (
        "hexagon",
        "Hexagon",
        2.0,
        1.35,
        r##"<polygon points="11,4 29,4 37,14 29,24 11,24 3,14"/>"##,
    ),
    (
        "star5",
        "Star",
        2.0,
        1.35,
        r##"<polygon points="20,3 23.5,12 33,12 25.5,18 28,27 20,21 12,27 14.5,18 7,12 16.5,12"/>"##,
    ),
    (
        "rightArrow",
        "Arrow",
        2.2,
        1.2,
        r##"<polygon points="4,9 24,9 24,4 37,14 24,24 24,19 4,19"/>"##,
    ),
    (
        "downArrow",
        "Down arrow",
        1.6,
        1.8,
        r##"<polygon points="15,3 25,3 25,16 35,16 20,26 5,16 15,16"/>"##,
    ),
    (
        "line",
        "Line",
        2.5,
        0.05,
        r##"<line x1="5" y1="24" x2="35" y2="4"/>"##,
    ),
    (
        "cloud",
        "Cloud",
        2.0,
        1.35,
        r##"<path d="M11 22a6 6 0 0 1 .6-11.9A8 8 0 0 1 27 9a6 6 0 0 1 1 12.9z"/>"##,
    ),
];

fn shape_icon(path: &str) -> String {
    format!(
        r#"<svg viewBox="0 0 40 28" fill="none" stroke="currentColor" stroke-width="2" stroke-linejoin="round" stroke-linecap="round" aria-hidden="true">{path}</svg>"#
    )
}

pub fn bulk(ui: &Ui, command: &str) {
    let indices = ui.selection.get_untracked();
    if indices.is_empty() {
        ui.toast("Select a shape first.", false);
        return;
    }
    let action = match command {
        "delete" => Action::DeleteShapes {
            slide: ui.current.get_untracked(),
            indices,
        },
        "duplicate" => Action::DuplicateShapes {
            slide: ui.current.get_untracked(),
            indices,
        },
        other => Action::ZOrder {
            slide: ui.current.get_untracked(),
            indices,
            op: other.to_string(),
        },
    };
    apply_action(ui, action, ActionOpts::default());
}

fn add_text(ui: &Ui) {
    let Some(slide) = ui.slide.get_untracked() else {
        return;
    };
    let width = 6.0_f64.min(slide.slide.width - 2.0).max(0.5);
    let height = 1.0;
    apply_action(
        ui,
        Action::AddText {
            slide: ui.current.get_untracked(),
            x: ((slide.slide.width - width) / 2.0).max(0.5),
            y: ((slide.slide.height - height) / 2.0).max(0.5),
            w: width,
            h: height,
            text: Some("New text".into()),
        },
        ActionOpts::default(),
    );
}

fn insert_shape(ui: &Ui, shape_type: &str, w: f64, h: f64) {
    ui.shape_picker.set(false);
    let Some(slide) = ui.slide.get_untracked() else {
        return;
    };
    let w = w.min(slide.slide.width - 0.5).max(0.1);
    let h = h.min(slide.slide.height - 0.5).max(0.05);
    apply_action(
        ui,
        Action::AddShape {
            slide: ui.current.get_untracked(),
            shape_type: shape_type.to_string(),
            x: ((slide.slide.width - w) / 2.0).max(0.25),
            y: ((slide.slide.height - h) / 2.0).max(0.25),
            w,
            h,
            text: None,
        },
        ActionOpts::default(),
    );
}

pub fn pick_image() {
    if let Some(input) = element_by_id::<HtmlInputElement>("image-input") {
        input.click();
    }
}

fn handle_image_file(ui: &Ui, file: web_sys::File) {
    let ui = ui.clone();
    leptos::task::spawn_local(async move {
        let blob = file.unchecked_ref::<Blob>();
        if blob.size() > 20.0 * 1024.0 * 1024.0 {
            ui.toast("Images must be 20 MB or smaller.", true);
            return;
        }
        let buffer = match JsFuture::from(blob.array_buffer()).await {
            Ok(value) => value,
            Err(_) => {
                ui.toast("Could not read the image", true);
                return;
            }
        };
        let bytes = js_sys::Uint8Array::new(&buffer).to_vec();
        let data = base64::engine::general_purpose::STANDARD.encode(bytes);
        let selected = ui.selection.get_untracked();
        let target = if selected.len() == 1 {
            ui.slide.get_untracked().and_then(|slide| {
                slide
                    .slide
                    .shapes
                    .into_iter()
                    .find(|shape| shape.index == selected[0] && shape.kind == "image")
            })
        } else {
            None
        };
        let slide = ui.current.get_untracked();
        if let Some(target) = target {
            apply_action(
                &ui,
                Action::ReplaceImage {
                    slide,
                    index: target.index,
                    name: file.name(),
                    data,
                },
                ActionOpts::keep_selection(),
            );
        } else {
            apply_action(
                &ui,
                Action::AddImage {
                    slide,
                    name: file.name(),
                    data,
                    x: None,
                    y: None,
                    w: None,
                    h: None,
                },
                ActionOpts::default(),
            );
        }
    });
}

pub fn start_present(ui: &Ui) {
    if let Some(document) = web_sys::window().and_then(|window| window.document())
        && let Some(root) = document.document_element()
    {
        let _ = root.request_fullscreen();
    }
    let ui = ui.clone();
    leptos::task::spawn_local(async move {
        match api::present().await {
            Ok(data) => {
                let index = ui.current.get_untracked();
                ui.presentation.set(Some(PresentationState {
                    data,
                    index: index.min(
                        ui.project
                            .get_untracked()
                            .map(|project| project.slides.len().saturating_sub(1))
                            .unwrap_or(0),
                    ),
                }));
                ui.close_sheets();
            }
            Err(error) => ui.toast(error.message, true),
        }
    });
}

pub fn stop_present(ui: &Ui) {
    ui.presentation.set(None);
    if let Some(window) = web_sys::window()
        && let Some(document) = window.document()
        && document.fullscreen_element().is_some()
    {
        document.exit_fullscreen();
    }
}

pub fn present_step(ui: &Ui, delta: i32) {
    if let Some(mut state) = ui.presentation.get_untracked() {
        let max = state.data.slides.len().saturating_sub(1);
        let next = (state.index as i32 + delta).clamp(0, max as i32) as usize;
        if next != state.index {
            state.index = next;
            ui.presentation.set(Some(state));
        }
    }
}

fn command(ui: &Ui, name: &str) {
    match name {
        "undo" => history_action(ui, true),
        "redo" => history_action(ui, false),
        "reload" => reload_from_disk(ui),
        "present" => start_present(ui),
        "add-text" => add_text(ui),
        "shape" => ui.shape_picker.set(true),
        "image" => pick_image(),
        "duplicate" | "delete" | "front" | "back" => bulk(ui, name),
        "add-slide" => apply_action(
            ui,
            Action::AddSlide {
                after: Some(ui.current.get_untracked()),
                section: None,
            },
            ActionOpts::default(),
        ),
        "add-section" => {
            let after = ui.project.get_untracked().and_then(|project| {
                let index = ui.current.get_untracked();
                project.slides.get(index).map(|slide| slide.section)
            });
            apply_action(
                ui,
                Action::AddSection {
                    after,
                    title: Some("New section".into()),
                },
                ActionOpts::default(),
            );
        }
        "duplicate-slide" => apply_action(
            ui,
            Action::DuplicateSlide {
                slide: ui.current.get_untracked(),
            },
            ActionOpts::default(),
        ),
        "delete-slide" => apply_action(
            ui,
            Action::DeleteSlide {
                slide: ui.current.get_untracked(),
            },
            ActionOpts::default(),
        ),
        "multi" => ui.multi.update(|value| *value = !*value),
        _ => {}
    }
}

#[component]
pub fn Toolbar(ui: Ui) -> impl IntoView {
    let buttons: &[(&str, &str, &str)] = &[
        ("undo", "Undo", "Undo"),
        ("redo", "Redo", "Redo"),
        ("add-text", "Text", "Add a text box"),
        ("shape", "Shape", "Insert a shape"),
        ("image", "Image", "Insert or replace an image"),
        ("duplicate", "Duplicate", "Duplicate selection"),
        ("delete", "Delete", "Delete selection"),
        ("front", "Front", "Bring to front"),
        ("back", "Back", "Send to back"),
        (
            "multi",
            "Multi-select",
            "Select multiple shapes: tap shapes to add or remove them",
        ),
        ("present", "Present", "Present (F5)"),
        ("reload", "Reload", "Reload from disk"),
    ];
    let button_ui = ui.clone();
    let toolbar = buttons
        .iter()
        .map(move |(cmd, label, title)| {
            let ui = button_ui.clone();
            let name = *cmd;
            view! {
                <button
                    data-cmd=name
                    title=*title
                    class:active=move || name == "multi" && ui.multi.get()
                    aria-pressed=move || if name == "multi" { ui.multi.get().to_string() } else { "false".into() }
                    on:click=move |_| command(&ui, name)
                >{*label}</button>
            }
        })
        .collect_view();

    let toggle_slides = ui.clone();
    let toggle_inspector = ui.clone();
    let status = {
        let ui = ui.clone();
        move || {
            let state = ui.status.get();
            view! {
                <span id="status" class:error=state.error>{state.text}</span>
            }
        }
    };
    let title = move || {
        ui.project
            .get()
            .map(|project| project.title)
            .filter(|title| !title.is_empty())
            .map(|title| format!("· {title}"))
            .unwrap_or_default()
    };

    view! {
        <header id="topbar">
            <div class="brand">
                <span class="dot"></span>
                <span>"gwen edit"</span>
                <span id="deck-title">{title}</span>
            </div>
            <nav class="toolbar" aria-label="Editor toolbar">{toolbar}</nav>
            <div class="top-actions">
                {status}
                <button
                    id="toggle-slides"
                    class="mobile-only"
                    on:click=move |_| toggle_slides.open_sheet(Sheet::Slides)
                >"Slides"</button>
                <button
                    id="toggle-inspector"
                    class="mobile-only"
                    on:click=move |_| toggle_inspector.open_sheet(Sheet::Inspector)
                >"Format"</button>
            </div>
        </header>
    }
}

#[component]
pub fn ShapePicker(ui: Ui) -> impl IntoView {
    let close_ui = ui.clone();
    view! {
        {move || {
            if !ui.shape_picker.get() {
                return ().into_any();
            }
            let grid_ui = ui.clone();
            let backdrop_ui = ui.clone();
            let grid = SHAPE_LIBRARY
                .iter()
                .map(move |(shape_type, label, w, h, path)| {
                    let ui = grid_ui.clone();
                    let shape_type = *shape_type;
                    view! {
                        <button
                            class="shape-choice"
                            type="button"
                            title=format!("Insert {label}")
                            on:click=move |_| insert_shape(&ui, shape_type, *w, *h)
                        >
                            <span inner_html=shape_icon(path)></span>
                            <span>{*label}</span>
                        </button>
                    }
                })
                .collect_view();
            view! {
                <div
                    id="shape-picker"
                    class="modal"
                    on:click=move |event| {
                        let backdrop = event.target()
                            .and_then(|target| target.dyn_into::<web_sys::Element>().ok())
                            .map(|target| target.id() == "shape-picker")
                            .unwrap_or(false);
                        if backdrop {
                            backdrop_ui.shape_picker.set(false);
                        }
                    }
                >
                    <div class="modal-card" role="dialog" aria-label="Insert shape">
                        <div class="modal-head">
                            <span>"Insert shape"</span>
                            <button aria-label="Close" on:click=move |_| close_ui.shape_picker.set(false)>"×"</button>
                        </div>
                        <div id="shape-grid" class="shape-grid">{grid}</div>
                    </div>
                </div>
            }
            .into_any()
        }}
    }
}

#[component]
pub fn ImageInput(ui: Ui) -> impl IntoView {
    view! {
        <input
            id="image-input"
            type="file"
            accept="image/png,image/jpeg,image/gif,image/bmp,image/tiff,image/svg+xml"
            hidden
            on:change=move |event| {
                let Some(input) = event.target().and_then(|target| target.dyn_into::<HtmlInputElement>().ok()) else {
                    return;
                };
                let file = input.files().and_then(|files| files.get(0));
                input.set_value("");
                if let Some(file) = file {
                    handle_image_file(&ui, file);
                }
            }
        />
    }
}

#[component]
pub fn Toast(ui: Ui) -> impl IntoView {
    view! {
        {move || {
            ui.toast.get().map(|toast| {
                view! {
                    <div id="toast" class:error=toast.error>{toast.message}</div>
                }
            })
        }}
    }
}

#[component]
pub fn Presentation(ui: Ui) -> impl IntoView {
    let down_ui = ui.clone();
    let up_ui = ui.clone();
    view! {
        {move || {
            let Some(state) = ui.presentation.get() else {
                return ().into_any();
            };
            let svg = state
                .data
                .slides
                .get(state.index)
                .cloned()
                .unwrap_or_default();
            let count = format!("{} / {}", state.index + 1, state.data.slides.len());
            let down = down_ui.clone();
            let up = up_ui.clone();
            view! {
                <div
                    id="presentation"
                    on:pointerdown=move |event: PointerEvent| {
                        down.interaction.borrow_mut().present_swipe_start = Some(event.client_x() as f64);
                    }
                    on:pointerup=move |event: PointerEvent| {
                        let start = up.interaction.borrow_mut().present_swipe_start.take();
                        if let Some(start) = start {
                            let dx = event.client_x() as f64 - start;
                            if dx.abs() > 40.0 {
                                present_step(&up, if dx < 0.0 { 1 } else { -1 });
                            } else {
                                present_step(&up, if event.shift_key() { -1 } else { 1 });
                            }
                        }
                    }
                >
                    <div id="present-image" inner_html=svg></div>
                    <div class="present-hud">
                        <span id="present-count">{count}</span>
                        <span>"Tap or swipe · use arrows · Esc to exit"</span>
                    </div>
                </div>
            }
            .into_any()
        }}
    }
}
