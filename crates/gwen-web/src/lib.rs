use gwen_editor_core::Action;
use leptos::mount::mount_to_body;
use leptos::prelude::*;
use wasm_bindgen::JsCast;
use wasm_bindgen::closure::Closure;
use web_sys::{Element, KeyboardEvent};

mod api;
mod geometry;
mod inspector;
mod slides;
mod stage;
mod state;
mod toolbar;

use inspector::Inspector;
use slides::SlidesPanel;
use stage::{Stage, ZoomBar, begin_text, relayout};
use state::{ActionOpts, Sheet, Ui, apply_action, boot, close_text_editor, history_action};
use toolbar::{
    ImageInput, Presentation, ShapePicker, Toast, Toolbar, bulk, present_step, start_present,
    stop_present,
};

fn is_editing_target(event: &KeyboardEvent) -> bool {
    event
        .target()
        .and_then(|target| target.dyn_into::<Element>().ok())
        .map(|element| {
            matches!(
                element.tag_name().to_ascii_uppercase().as_str(),
                "INPUT" | "TEXTAREA" | "SELECT"
            )
        })
        .unwrap_or(false)
}

fn handle_keydown(ui: &Ui, event: &KeyboardEvent) {
    if ui.presentation.get_untracked().is_some() {
        match event.key().as_str() {
            "ArrowRight" | " " | "PageDown" => {
                event.prevent_default();
                present_step(ui, 1);
            }
            "ArrowLeft" | "PageUp" => {
                event.prevent_default();
                present_step(ui, -1);
            }
            "Home" => {
                event.prevent_default();
                if let Some(mut state) = ui.presentation.get_untracked() {
                    state.index = 0;
                    ui.presentation.set(Some(state));
                }
            }
            "End" => {
                event.prevent_default();
                if let Some(mut state) = ui.presentation.get_untracked() {
                    state.index = state.data.slides.len().saturating_sub(1);
                    ui.presentation.set(Some(state));
                }
            }
            "Escape" => {
                event.prevent_default();
                stop_present(ui);
            }
            _ => {}
        }
        return;
    }

    if ui.shape_picker.get_untracked() {
        if event.key() == "Escape" {
            event.prevent_default();
            ui.shape_picker.set(false);
        }
        return;
    }

    if is_editing_target(event) {
        return;
    }

    let key = event.key();
    let lower = key.to_ascii_lowercase();
    let modifier = event.ctrl_key() || event.meta_key();

    if modifier && lower == "z" {
        event.prevent_default();
        if event.shift_key() {
            history_action(ui, false);
        } else {
            history_action(ui, true);
        }
        return;
    }
    if modifier && lower == "y" {
        event.prevent_default();
        history_action(ui, false);
        return;
    }
    if modifier && lower == "d" {
        event.prevent_default();
        bulk(ui, "duplicate");
        return;
    }
    if modifier && lower == "s" {
        event.prevent_default();
        return;
    }
    if key == "F5" {
        event.prevent_default();
        start_present(ui);
        return;
    }
    if key == "Escape" {
        close_text_editor(ui, false);
        ui.selection.set(Vec::new());
        ui.close_sheets();
        ui.shape_picker.set(false);
        return;
    }
    if key.starts_with("Arrow") && !ui.selection.get_untracked().is_empty() {
        event.prevent_default();
        let amount = if event.shift_key() { 0.5 } else { 0.1 };
        let dx = match key.as_str() {
            "ArrowLeft" => -amount,
            "ArrowRight" => amount,
            _ => 0.0,
        };
        let dy = match key.as_str() {
            "ArrowUp" => -amount,
            "ArrowDown" => amount,
            _ => 0.0,
        };
        apply_action(
            ui,
            Action::Move {
                slide: ui.current.get_untracked(),
                indices: ui.selection.get_untracked(),
                dx,
                dy,
            },
            ActionOpts::keep_selection(),
        );
        return;
    }
    if (key == "Delete" || key == "Backspace") && !ui.selection.get_untracked().is_empty() {
        event.prevent_default();
        bulk(ui, "delete");
        return;
    }
    if (key == "Enter" || key == "F2") && ui.selection.get_untracked().len() == 1 {
        event.prevent_default();
        let index = ui.selection.get_untracked()[0];
        begin_text(ui, index);
    }
}

fn install_viewport_listener(ui: &Ui) {
    let Some(window) = web_sys::window() else {
        return;
    };
    let ui = ui.clone();
    let update = move || {
        let height = web_sys::window()
            .and_then(|window| window.visual_viewport())
            .map(|viewport| viewport.height())
            .or_else(|| {
                web_sys::window()
                    .and_then(|window| window.inner_height().ok())
                    .and_then(|value| value.as_f64())
            })
            .unwrap_or(0.0);
        if let Some(document) = web_sys::window().and_then(|window| window.document())
            && let Some(root) = document
                .document_element()
                .and_then(|element| element.dyn_into::<web_sys::HtmlElement>().ok())
            && height > 0.0
        {
            let _ = root
                .style()
                .set_property("--app-height", &format!("{height}px"));
        }
        if ui.text_edit.get_untracked().is_some()
            && let Some(editor) = state::element_by_id::<web_sys::HtmlElement>("text-editor")
        {
            if height > 0.0 {
                let _ = editor
                    .style()
                    .set_property("max-height", &format!("{}px", (height - 120.0).max(120.0)));
            }
            editor.scroll_into_view();
        }
        relayout(&ui);
    };
    update();
    if let Some(viewport) = window.visual_viewport() {
        let closure = Closure::<dyn FnMut()>::new(update);
        let _ =
            viewport.add_event_listener_with_callback("resize", closure.as_ref().unchecked_ref());
        closure.forget();
    }
}

#[component]
fn App() -> impl IntoView {
    let ui = Ui::new();
    let ui_key = ui.clone();
    window_event_listener(leptos::ev::keydown, move |event| {
        handle_keydown(&ui_key, &event);
    });
    let ui_resize = ui.clone();
    window_event_listener(leptos::ev::resize, move |_| {
        ui_resize.refresh_media();
        relayout(&ui_resize);
    });
    install_viewport_listener(&ui);
    boot(&ui);

    let scrim_ui = ui.clone();
    let ui_relayout_center = ui.clone();
    Effect::new(move |_| {
        let _ = ui_relayout_center.slide.get();
        relayout(&ui_relayout_center);
    });

    let layout_slides = ui.clone();
    let layout_inspector = ui.clone();
    let layout_inspector_open = ui.clone();
    view! {
        <Toolbar ui=ui.clone() />
        <main
            id="workspace"
            class:slides-folded=move || layout_slides.slides_folded()
            class:inspector-folded=move || layout_inspector.inspector_folded()
            class:inspector-open=move || layout_inspector_open.sheet.get() == Sheet::Inspector
        >
            <SlidesPanel ui=ui.clone() />
            <section id="stage-area" aria-label="Slide canvas">
                <Stage ui=ui.clone() />
                <ZoomBar ui=ui.clone() />
            </section>
            <Inspector ui=ui.clone() />
            {move || {
                (scrim_ui.sheet.get() != Sheet::None).then(|| {
                    let ui = scrim_ui.clone();
                    view! { <div id="scrim" on:click=move |_| ui.close_sheets()></div> }
                })
            }}
        </main>
        <ShapePicker ui=ui.clone() />
        <ImageInput ui=ui.clone() />
        <Toast ui=ui.clone() />
        <Presentation ui=ui.clone() />
    }
}

#[wasm_bindgen::prelude::wasm_bindgen(start)]
pub fn start() {
    console_error_panic_hook::set_once();
    mount_to_body(App);
}
