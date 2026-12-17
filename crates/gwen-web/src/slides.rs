//! Slides and sections panel, including touch-friendly thumbnail reordering.

use gwen_editor_core::Action;
use leptos::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{Element, HtmlInputElement, KeyboardEvent, PointerEvent};

use crate::state::{ActionOpts, Sheet, SlideDragView, Ui, apply_action, input_value, select_slide};

fn section_panel_add(ui: &Ui, section: usize) {
    apply_action(
        ui,
        Action::AddSlide {
            after: None,
            section: Some(section),
        },
        ActionOpts::default(),
    );
}

fn rename_section(ui: &Ui, section: usize, old: &str, input: &HtmlInputElement) {
    let value = input.value().trim().to_string();
    if value.is_empty() {
        input.set_value(old);
        ui.toast("Section names cannot be empty.", true);
        return;
    }
    if value != old {
        apply_action(
            ui,
            Action::RenameSection {
                section,
                title: value,
            },
            ActionOpts::default(),
        );
    }
}

fn delete_section(ui: &Ui, section: usize, title: &str) {
    let confirmed = web_sys::window()
        .and_then(|window| {
            window
                .confirm_with_message(&format!(
                    "Delete section \"{title}\"? Its slides move to the previous section."
                ))
                .ok()
        })
        .unwrap_or(false);
    if confirmed {
        apply_action(ui, Action::DeleteSection { section }, ActionOpts::default());
    }
}

fn slide_pointer_down(ui: &Ui, slide: usize, event: &PointerEvent) {
    event.prevent_default();
    event.stop_propagation();
    let Some(target) = event
        .current_target()
        .and_then(|target| target.dyn_into::<Element>().ok())
    else {
        return;
    };
    let _ = target.set_pointer_capture(event.pointer_id());
    ui.slide_drag.set(Some(SlideDragView {
        from: slide,
        pointer_id: event.pointer_id(),
        start_y: event.client_y() as f64,
        active: false,
        target: None,
        after: false,
        section: None,
    }));
}

fn slide_pointer_move(ui: &Ui, event: &PointerEvent) {
    let Some(mut drag) = ui.slide_drag.get_untracked() else {
        return;
    };
    if drag.pointer_id != event.pointer_id() {
        return;
    }
    if !drag.active && (event.client_y() as f64 - drag.start_y).abs() < 5.0 {
        return;
    }
    if !drag.active {
        drag.active = true;
    }
    let y = event.client_y() as f64;
    let under = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| {
            document.element_from_point(event.client_x() as f32, event.client_y() as f32)
        });
    drag.target = None;
    drag.after = false;
    drag.section = None;
    if let Some(under) = under {
        if let Ok(Some(thumb)) = under.closest(".thumb")
            && let (Some(section), Some(index)) = (
                thumb
                    .get_attribute("data-section")
                    .and_then(|value| value.parse::<usize>().ok()),
                thumb
                    .get_attribute("data-slide")
                    .and_then(|value| value.parse::<usize>().ok()),
            )
            && index != drag.from
        {
            let rect = thumb.get_bounding_client_rect();
            drag.target = Some(index);
            drag.section = Some(section);
            drag.after = y > rect.top() + rect.height() / 2.0;
            ui.slide_drag.set(Some(drag));
            return;
        }
        let body = under
            .closest("[data-section-body]")
            .ok()
            .flatten()
            .or_else(|| {
                under
                    .closest(".section-block")
                    .ok()
                    .flatten()
                    .and_then(|block| block.query_selector("[data-section-body]").ok().flatten())
            });
        if let Some(body) = body
            && let Some(section) = body
                .get_attribute("data-section-body")
                .and_then(|value| value.parse::<usize>().ok())
        {
            drag.section = Some(section);
            drag.after = true;
        }
    }
    ui.slide_drag.set(Some(drag));
}

fn slide_pointer_up(ui: &Ui, event: &PointerEvent) {
    let Some(drag) = ui.slide_drag.get_untracked() else {
        return;
    };
    if drag.pointer_id != event.pointer_id() {
        return;
    }
    ui.slide_drag.set(None);
    if !drag.active {
        return;
    }
    let Some(target_section) = drag.section else {
        return;
    };
    let Some(project) = ui.project.get_untracked() else {
        return;
    };
    let Some(source) = project.slides.get(drag.from) else {
        return;
    };
    let source_section = source.section;
    let Some(source_position) = project
        .sections
        .get(source_section)
        .and_then(|section| section.slides.iter().position(|&idx| idx == drag.from))
    else {
        return;
    };
    let Some(section) = project.sections.get(target_section) else {
        return;
    };
    let mut to;
    if let Some(target) = drag.target {
        let Some(target_position) = section.slides.iter().position(|&idx| idx == target) else {
            return;
        };
        to = target_position;
        if source_section == target_section && source_position < target_position {
            to = to.saturating_sub(1);
        }
        if drag.after {
            to += 1;
        }
    } else {
        to = section.slides.len();
        if source_section == target_section {
            to = to.saturating_sub(1);
        }
    }
    to = to.min(section.slides.len());
    if source_section == target_section && to == source_position {
        return;
    }
    apply_action(
        ui,
        Action::MoveSlide {
            from: drag.from,
            to,
            section: Some(target_section),
        },
        ActionOpts::default(),
    );
}

fn slide_pointer_cancel(ui: &Ui, event: &PointerEvent) {
    let matches = ui
        .slide_drag
        .get_untracked()
        .is_some_and(|drag| drag.pointer_id == event.pointer_id());
    if matches {
        ui.slide_drag.set(None);
    }
}

fn thumb_keydown(ui: &Ui, slide_index: usize, event: &KeyboardEvent) {
    if let Some(target) = event
        .target()
        .and_then(|target| target.dyn_into::<Element>().ok())
        && target.closest(".thumb-grip").ok().flatten().is_some()
    {
        return;
    }
    if event.alt_key() && (event.key() == "ArrowUp" || event.key() == "ArrowDown") {
        event.prevent_default();
        let total = ui
            .project
            .get_untracked()
            .map(|project| project.slides.len())
            .unwrap_or(0);
        let to = if event.key() == "ArrowUp" {
            slide_index.checked_sub(1)
        } else if slide_index + 1 < total {
            Some(slide_index + 1)
        } else {
            None
        };
        if let Some(to) = to {
            apply_action(
                ui,
                Action::MoveSlide {
                    from: slide_index,
                    to,
                    section: None,
                },
                ActionOpts::default(),
            );
        }
    } else if event.key() == "Enter" || event.key() == " " {
        event.prevent_default();
        select_slide(ui, slide_index);
    }
}

#[component]
pub fn SlidesPanel(ui: Ui) -> impl IntoView {
    let list_ui = ui.clone();
    let list = move || {
        let Some(project) = list_ui.project.get() else {
            return ().into_any();
        };
        let revision = project.revision;
        let existing_sections = project.sections.len();
        let ui_sections = list_ui.clone();
        project
            .sections
            .iter()
            .enumerate()
            .map(move |(section_index, section)| {
                let ui = ui_sections.clone();
                let ui_title = ui.clone();
                let ui_add = ui.clone();
                let ui_remove = ui.clone();
                let old_title = if section.title.is_empty() {
                    format!("Section {}", section_index + 1)
                } else {
                    section.title.clone()
                };
                let title = old_title.clone();
                let old_title_key = old_title.clone();
                let old_title_change = old_title.clone();
                let old_title_delete = old_title.clone();
                let section_slides = section.slides.clone();
                let has_slides = !section_slides.is_empty();
                let ui_drop = ui.clone();
                let thumbs_ui = ui.clone();
                let thumbs = section_slides
                    .into_iter()
                    .filter_map(|slide_index| {
                        let meta = project.slides.get(slide_index).cloned()?;
                        let ui = thumbs_ui.clone();
                        let ui_click = ui.clone();
                        let ui_key = ui.clone();
                        let ui_down = ui.clone();
                        let ui_move = ui.clone();
                        let ui_up = ui.clone();
                        let ui_cancel = ui.clone();
                        let ui_active = ui.clone();
                        let ui_dragging = ui.clone();
                        let ui_drop_before = ui.clone();
                        let ui_drop_after = ui.clone();
                        let src = format!("/api/slide/{slide_index}.svg?rev={revision}");
                        Some(view! {
                            <div
                                class="thumb"
                                class:active=move || ui_active.current.get() == slide_index
                                class:dragging=move || ui_dragging.slide_drag.get().is_some_and(|drag| drag.active && drag.from == slide_index)
                                class:drop-before=move || ui_drop_before.slide_drag.get().is_some_and(|drag| drag.active && drag.section == Some(section_index) && drag.target == Some(slide_index) && !drag.after)
                                class:drop-after=move || ui_drop_after.slide_drag.get().is_some_and(|drag| drag.active && drag.section == Some(section_index) && drag.target == Some(slide_index) && drag.after)
                                tabindex="0"
                                role="button"
                                data-slide=slide_index.to_string()
                                data-section=section_index.to_string()
                                on:click=move |_| select_slide(&ui_click, slide_index)
                                on:keydown=move |event: KeyboardEvent| thumb_keydown(&ui_key, slide_index, &event)
                            >
                                <img src=src alt=meta.stem.clone() />
                                <div class="thumb-meta">
                                    <span class="thumb-name">{meta.stem}</span>
                                    <span
                                        class="thumb-grip"
                                        title="Drag to reorder"
                                        aria-label="Drag to reorder"
                                        on:pointerdown=move |event: PointerEvent| slide_pointer_down(&ui_down, slide_index, &event)
                                        on:pointermove=move |event: PointerEvent| slide_pointer_move(&ui_move, &event)
                                        on:pointerup=move |event: PointerEvent| slide_pointer_up(&ui_up, &event)
                                        on:pointercancel=move |event: PointerEvent| slide_pointer_cancel(&ui_cancel, &event)
                                        on:click=move |event| event.stop_propagation()
                                    >"⠿"</span>
                                </div>
                            </div>
                        })
                    })
                    .collect_view();
                view! {
                    <div class="section-block" data-section=section_index.to_string()>
                        <div class="section-head">
                            <input
                                class="section-title-input"
                                aria-label="Section name"
                                prop:value=title
                                on:keydown=move |event: KeyboardEvent| {
                                    if event.key() == "Enter" {
                                        event.prevent_default();
                                        if let Some(input) = event.target().and_then(|t| t.dyn_into::<HtmlInputElement>().ok()) {
                                            let _ = input.blur();
                                        }
                                    } else if event.key() == "Escape"
                                        && let Some(input) = event.target().and_then(|t| t.dyn_into::<HtmlInputElement>().ok()) {
                                            input.set_value(&old_title_key);
                                            let _ = input.blur();
                                        }
                                }
                                on:change=move |event| {
                                    if let Some(input) = event.target().and_then(|t| t.dyn_into::<HtmlInputElement>().ok()) {
                                        rename_section(&ui_title, section_index, &old_title_change, &input);
                                    } else {
                                        let _ = input_value(&event);
                                    }
                                }
                            />
                            <div class="section-tools">
                                <button
                                    title="Add a slide to this section"
                                    on:click=move |_| section_panel_add(&ui_add, section_index)
                                >"+"</button>
                                <button
                                    title="Delete this section"
                                    disabled=existing_sections <= 1
                                    on:click=move |_| delete_section(&ui_remove, section_index, &old_title_delete)
                                >"×"</button>
                            </div>
                        </div>
                        <div
                            class="section-body"
                            class:drop-into=move || ui_drop.slide_drag.get().is_some_and(|drag| drag.active && drag.section == Some(section_index) && drag.target.is_none())
                            data-section-body=section_index.to_string()
                        >
                            {if !has_slides {
                                view! { <div class="section-empty">"Drop a slide here"</div> }.into_any()
                            } else {
                                thumbs.into_any()
                            }}
                        </div>
                    </div>
                }
            })
            .collect_view()
            .into_any()
    };

    let add_ui = ui.clone();
    let add_slide_ui = ui.clone();
    let dup_ui = ui.clone();
    let del_ui = ui.clone();
    let add_section_ui = ui.clone();

    view! {
        <aside id="slides-panel" class="panel" class:open=move || ui.sheet.get() == Sheet::Slides>
            <div class="panel-head">
                <span>"Slides"</span>
                <div class="panel-tools">
                    <button
                        title="Add slide"
                        on:click=move |_| apply_action(
                            &add_slide_ui,
                            Action::AddSlide { after: Some(add_slide_ui.current.get_untracked()), section: None },
                            ActionOpts::default(),
                        )
                    >"+"</button>
                    <button
                        title="Duplicate slide"
                        on:click=move |_| apply_action(
                            &dup_ui,
                            Action::DuplicateSlide { slide: dup_ui.current.get_untracked() },
                            ActionOpts::default(),
                        )
                    >"⧉"</button>
                    <button
                        title="Delete slide"
                        on:click=move |_| apply_action(
                            &del_ui,
                            Action::DeleteSlide { slide: del_ui.current.get_untracked() },
                            ActionOpts::default(),
                        )
                    >"−"</button>
                </div>
            </div>
            <div id="slide-list">
                {list}
                <div class="section-add-row">
                    <button
                        on:click=move |_| {
                            let after = add_ui
                                .project
                                .get_untracked()
                                .and_then(|project| {
                                    let index = add_ui.current.get_untracked();
                                    project.slides.get(index).map(|slide| slide.section)
                                });
                            apply_action(
                                &add_section_ui,
                                Action::AddSection { after, title: Some("New section".into()) },
                                ActionOpts::default(),
                            );
                        }
                    >"+ Add section"</button>
                </div>
            </div>
        </aside>
    }
}
