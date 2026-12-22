//! Properties panel for slide, single shape, and multi-selection editing.

use std::collections::BTreeMap;

use gwen_editor_core::{Action, ParagraphView, ShapeView, SlideView};
use leptos::prelude::*;
use serde_json::{Value as Json, json};
use wasm_bindgen::JsCast;
use web_sys::{HtmlInputElement, HtmlTextAreaElement};

use crate::geometry::{color_value, format_inches, normalize_hex};
use crate::state::{
    ActionOpts, Sheet, Ui, apply_action, element_by_id, input_value, textarea_value,
};
use crate::toolbar::bulk;

fn field(label: &str, input: AnyView) -> AnyView {
    view! {
        <label class="field">
            <span>{label.to_string()}</span>
            {input}
        </label>
    }
    .into_any()
}

fn shape_keys(ui: &Ui, index: usize, keys: BTreeMap<String, Json>, keep_sheet: bool) {
    let _ = keep_sheet;
    let opts = ActionOpts::keep_selection_and_sheet();
    apply_action(
        ui,
        Action::SetShape {
            slide: ui.current.get_untracked(),
            index,
            keys,
        },
        opts,
    );
}

fn single_key(ui: &Ui, index: usize, key: &str, value: Json, keep_sheet: bool) {
    let mut keys = BTreeMap::new();
    keys.insert(key.to_string(), value);
    shape_keys(ui, index, keys, keep_sheet);
}

fn coord_field(
    ui: &Ui,
    shape: &ShapeView,
    key: &'static str,
    label: &str,
    disabled: bool,
) -> AnyView {
    let raw = match key {
        "x" => shape.x_raw.clone(),
        "y" => shape.y_raw.clone(),
        "w" => shape.w_raw.clone(),
        _ => shape.h_raw.clone(),
    };
    let value = match key {
        "x" => shape.x,
        "y" => shape.y,
        "w" => shape.w,
        _ => shape.h,
    };
    let value = raw.unwrap_or_else(|| format_inches(value));
    let ui = ui.clone();
    let index = shape.index;
    field(
        label,
        view! {
            <input
                type="text"
                prop:value=value
                disabled=disabled
                placeholder="1in, 2.5cm, 72pt, 50%"
                title="Length: EMU integer, or a value with in, cm, mm, pt or %"
                autocomplete="off"
                spellcheck="false"
                on:change=move |event| {
                    let text = input_value(&event).trim().to_string();
                    if text.is_empty() {
                        return;
                    }
                    apply_action(
                        &ui,
                        Action::SetGeometry {
                            slide: ui.current.get_untracked(),
                            index,
                            key: key.to_string(),
                            value: text,
                        },
                        ActionOpts::keep_selection_and_sheet(),
                    );
                }
            />
        }
        .into_any(),
    )
}

fn number_field(
    ui: &Ui,
    index: usize,
    label: &str,
    value: f64,
    step: &'static str,
    disabled: bool,
    apply: fn(&Ui, usize, f64),
) -> AnyView {
    let ui = ui.clone();
    field(
        label,
        view! {
            <input
                type="number"
                step=step
                prop:value=if value.is_finite() { value.to_string() } else { String::new() }
                disabled=disabled
                on:change=move |event| {
                    let Some(input) = event.target().and_then(|target| target.dyn_into::<HtmlInputElement>().ok()) else {
                        return;
                    };
                    let parsed = input.value_as_number();
                    if parsed.is_finite() {
                        apply(&ui, index, parsed);
                    }
                }
            />
        }
        .into_any(),
    )
}

fn apply_rotate(ui: &Ui, index: usize, value: f64) {
    single_key(ui, index, "rotate", Json::from(value), false);
}

fn apply_font_size(ui: &Ui, index: usize, value: f64) {
    single_key(ui, index, "font_size", Json::from(value), false);
}

fn apply_line_width(ui: &Ui, index: usize, value: f64) {
    let color = ui
        .slide
        .get_untracked()
        .and_then(|slide| {
            slide
                .slide
                .shapes
                .into_iter()
                .find(|shape| shape.index == index)
        })
        .map(|shape| {
            let line = color_value(shape.effective.get("line"));
            if line.is_empty() {
                "333333".to_string()
            } else {
                line
            }
        })
        .unwrap_or_else(|| "333333".to_string());
    single_key(
        ui,
        index,
        "line",
        json!({"color": color, "width": value}),
        false,
    );
}

fn text_field(
    ui: &Ui,
    index: usize,
    label: &str,
    value: String,
    placeholder: &'static str,
    key: &'static str,
) -> AnyView {
    let ui = ui.clone();
    field(
        label,
        view! {
            <input
                type="text"
                prop:value=value
                placeholder=placeholder
                on:change=move |event| {
                    let value = input_value(&event);
                    let json = if value.trim().is_empty() {
                        Json::Null
                    } else {
                        Json::String(value)
                    };
                    single_key(&ui, index, key, json, false);
                }
            />
        }
        .into_any(),
    )
}

fn select_field(
    ui: &Ui,
    index: usize,
    label: &str,
    value: String,
    options: &'static [&'static str],
    key: &'static str,
) -> AnyView {
    let ui = ui.clone();
    let selected_value = value.clone();
    field(
        label,
        view! {
            <select
                prop:value=value
                on:change=move |event| {
                    let value = input_value(&event);
                    single_key(&ui, index, key, Json::String(value), false);
                }
            >
                {options.iter().map(move |option| {
                    let selected = *option == selected_value;
                    view! { <option value=*option selected=selected>{*option}</option> }
                }).collect_view()}
            </select>
        }
        .into_any(),
    )
}

fn checkbox_field(ui: &Ui, index: usize, label: &str, checked: bool, key: &'static str) -> AnyView {
    let ui = ui.clone();
    view! {
        <label class="inline">
            <input
                type="checkbox"
                prop:checked=checked
                on:change=move |event| {
                    let checked = event
                        .target()
                        .and_then(|target| target.dyn_into::<HtmlInputElement>().ok())
                        .map(|input| input.checked())
                        .unwrap_or(false);
                    single_key(
                        &ui,
                        index,
                        key,
                        if checked { Json::Bool(true) } else { Json::Null },
                        false,
                    );
                }
            />
            <span>{label.to_string()}</span>
        </label>
    }
    .into_any()
}

fn paragraph_editor(
    ui: &Ui,
    shape_index: usize,
    paragraph_index: usize,
    paragraph: ParagraphView,
) -> AnyView {
    let textarea_id = format!("para-{shape_index}-{paragraph_index}");
    let ui = ui.clone();
    view! {
        <div class="para-row">
            <textarea
                id=textarea_id.clone()
                rows="3"
                prop:value=paragraph.text
            ></textarea>
            <button
                on:click=move |_| {
                    let text = element_by_id::<HtmlTextAreaElement>(&textarea_id)
                        .map(|textarea| textarea.value())
                        .unwrap_or_default();
                    apply_action(
                        &ui,
                        Action::SetParagraph {
                            slide: ui.current.get_untracked(),
                            index: shape_index,
                            paragraph: paragraph_index,
                            text,
                        },
                        ActionOpts::keep_selection_and_sheet(),
                    );
                }
            >"Apply"</button>
        </div>
    }
    .into_any()
}

fn slide_view(ui: Ui, slide: SlideView) -> AnyView {
    let slide_index = ui.current.get_untracked();
    let bg = color_value(Some(&slide.background));
    let bg_hex = normalize_hex(&bg).unwrap_or_else(|| "#ffffff".into());
    let notes = slide.notes.clone().unwrap_or_default();
    let stem = ui
        .project
        .get_untracked()
        .and_then(|project| {
            project
                .slides
                .get(slide_index)
                .map(|meta| meta.stem.clone())
        })
        .unwrap_or_default();
    let name = format!("{stem}.toml");
    let dims = format!("{:.2} × {:.2} in", slide.width, slide.height);

    let ui_bg = ui.clone();
    let ui_clear = ui.clone();
    let ui_notes = ui.clone();
    let ui_dup = ui.clone();
    let ui_del = ui.clone();

    view! {
        <div class="inspector-section">
            <h3>"Slide"</h3>
            <label class="field">
                <span>"Name"</span>
                <input type="text" prop:value=name disabled />
            </label>
            <p class="note">{dims}</p>
            <p class="note">"Select a shape to edit it. Drag a selected shape to move it; drag handles to resize; double-click a shape to edit its text."</p>
        </div>
        <div class="inspector-section">
            <h3>"Background"</h3>
            <div class="color-row">
                <input
                    type="color"
                    prop:value=bg_hex
                    on:change=move |event| {
                        let value = input_value(&event);
                        apply_action(
                            &ui_bg,
                            Action::SetSlide {
                                slide: ui_bg.current.get_untracked(),
                                background: Some(Some(Json::String(value))),
                                notes: None,
                            },
                            ActionOpts::keep_selection_and_sheet(),
                        );
                    }
                />
                <button
                    title="Use the master background"
                    on:click=move |_| apply_action(
                        &ui_clear,
                        Action::SetSlide {
                            slide: ui_clear.current.get_untracked(),
                            background: Some(None),
                            notes: None,
                        },
                        ActionOpts::keep_selection_and_sheet(),
                    )
                >"Clear"</button>
            </div>
            <p class="note">"Clear removes the slide override and shows the master background."</p>
        </div>
        <div class="inspector-section">
            <h3>"Speaker notes"</h3>
            <textarea
                rows="4"
                placeholder="Speaker notes"
                prop:value=notes
                on:change=move |event| {
                    let value = textarea_value(&event);
                    apply_action(
                        &ui_notes,
                        Action::SetSlide {
                            slide: ui_notes.current.get_untracked(),
                            background: None,
                            notes: Some(value),
                        },
                        ActionOpts::keep_selection_and_sheet(),
                    );
                }
            ></textarea>
        </div>
        <div class="inspector-section">
            <h3>"Slide actions"</h3>
            <div class="inline wrap">
                <button on:click=move |_| apply_action(
                    &ui_dup,
                    Action::DuplicateSlide { slide: ui_dup.current.get_untracked() },
                    ActionOpts::default(),
                )>"Duplicate slide"</button>
                <button on:click=move |_| apply_action(
                    &ui_del,
                    Action::DeleteSlide { slide: ui_del.current.get_untracked() },
                    ActionOpts::default(),
                )>"Delete slide"</button>
            </div>
        </div>
    }
    .into_any()
}

fn multi_view(ui: Ui, indices: Vec<usize>, count: usize) -> AnyView {
    let align_ui = ui.clone();
    let align_indices = indices.clone();
    let align_buttons = ["left", "center", "right", "top", "middle", "bottom"]
        .into_iter()
        .map(move |edge| {
            let ui = align_ui.clone();
            let indices = align_indices.clone();
            view! {
                <button on:click=move |_| apply_action(
                    &ui,
                    Action::Align {
                        slide: ui.current.get_untracked(),
                        indices: indices.clone(),
                        edge: edge.to_string(),
                    },
                    ActionOpts::keep_selection_and_sheet(),
                )>{edge}</button>
            }
        })
        .collect_view();
    let dist_ui_h = ui.clone();
    let dist_ui_v = ui.clone();
    let dist_indices_h = indices.clone();
    let dist_indices_v = indices.clone();
    let bulk_d = ui.clone();
    let bulk_del = ui.clone();
    let bulk_f = ui.clone();
    let bulk_b = ui.clone();
    view! {
        <div class="inspector-section">
            <h3>{format!("{count} shapes selected")}</h3>
            <p class="note">"Move the selection together, or align and distribute it here."</p>
            <div class="inline wrap">
                <button on:click=move |_| bulk(&bulk_d, "duplicate")>"Duplicate"</button>
                <button on:click=move |_| bulk(&bulk_del, "delete")>"Delete"</button>
                <button on:click=move |_| bulk(&bulk_f, "front")>"Bring front"</button>
                <button on:click=move |_| bulk(&bulk_b, "back")>"Send back"</button>
            </div>
        </div>
        <div class="inspector-section">
            <h3>"Align"</h3>
            <div class="inline wrap">{align_buttons}</div>
        </div>
        <div class="inspector-section">
            <h3>"Distribute"</h3>
            <div class="inline wrap">
                <button
                    disabled=count < 3
                    on:click=move |_| apply_action(
                        &dist_ui_h,
                        Action::Distribute {
                            slide: dist_ui_h.current.get_untracked(),
                            indices: dist_indices_h.clone(),
                            axis: "horizontal".into(),
                        },
                        ActionOpts::keep_selection_and_sheet(),
                    )
                >"Horizontally"</button>
                <button
                    disabled=count < 3
                    on:click=move |_| apply_action(
                        &dist_ui_v,
                        Action::Distribute {
                            slide: dist_ui_v.current.get_untracked(),
                            indices: dist_indices_v.clone(),
                            axis: "vertical".into(),
                        },
                        ActionOpts::keep_selection_and_sheet(),
                    )
                >"Vertically"</button>
            </div>
            <p class="note">"Distribute needs at least three selected shapes."</p>
        </div>
    }
    .into_any()
}

fn shape_view(ui: Ui, shape: ShapeView) -> AnyView {
    let index = shape.index;
    let effective = shape.effective.clone();
    let header = format!("{} · #{}", shape.ty, index);
    let placeholder_note = shape.placeholder.as_ref().map(|placeholder| {
        format!("Placeholder “{placeholder}”. Geometry comes from the master; text and styles are editable.")
    });
    let image_note = shape.image_src.as_ref().map(|src| format!("Image: {src}"));
    let is_table = shape.kind == "table";
    let rotate_locked = shape.move_locked || is_table;

    let x_field = coord_field(&ui, &shape, "x", "X", shape.move_locked);
    let y_field = coord_field(&ui, &shape, "y", "Y", shape.move_locked);
    let w_field = coord_field(&ui, &shape, "w", "W", shape.resize_locked);
    let h_field = coord_field(&ui, &shape, "h", "H", shape.resize_locked);
    let rotate_field = number_field(
        &ui,
        index,
        "Rotate (°)",
        shape.rotate,
        "0.1",
        rotate_locked,
        apply_rotate,
    );

    let text_section = if !shape.paragraphs.is_empty() {
        shape
            .paragraphs
            .iter()
            .enumerate()
            .map(|(paragraph_index, paragraph)| {
                paragraph_editor(&ui, index, paragraph_index, paragraph.clone())
            })
            .collect_view()
            .into_any()
    } else if shape.kind != "image" && shape.kind != "table" {
        let text = shape.text.clone().unwrap_or_default();
        let ui_text = ui.clone();
        view! {
            <textarea
                rows="5"
                placeholder="Type text for this shape"
                prop:value=text
                on:change=move |event| {
                    let value = textarea_value(&event);
                    single_key(
                        &ui_text,
                        index,
                        "text",
                        if value.is_empty() { Json::Null } else { Json::String(value) },
                        false,
                    );
                }
            ></textarea>
        }
        .into_any()
    } else {
        view! { <p class="note">"No text on this shape."</p> }.into_any()
    };

    let font_face = effective
        .get("fontFace")
        .and_then(Json::as_str)
        .unwrap_or_default()
        .to_string();
    let font_size = effective
        .get("fontSize")
        .and_then(Json::as_f64)
        .unwrap_or(18.0);
    let color = color_value(effective.get("color"));
    let align = effective
        .get("align")
        .and_then(Json::as_str)
        .unwrap_or("left")
        .to_string();
    let valign = effective
        .get("valign")
        .and_then(Json::as_str)
        .unwrap_or("top")
        .to_string();
    let bold = effective
        .get("bold")
        .and_then(Json::as_bool)
        .unwrap_or(false);
    let italic = effective
        .get("italic")
        .and_then(Json::as_bool)
        .unwrap_or(false);
    let underline = effective
        .get("underline")
        .and_then(Json::as_bool)
        .unwrap_or(false);

    let font_field = text_field(&ui, index, "Font", font_face, "theme font", "font_face");
    let size_field = number_field(
        &ui,
        index,
        "Size (pt)",
        font_size,
        "1",
        false,
        apply_font_size,
    );
    let color_field = text_field(
        &ui,
        index,
        "Color",
        color.clone(),
        "RRGGBB or theme",
        "color",
    );
    let align_field = select_field(
        &ui,
        index,
        "Align",
        align,
        &["left", "center", "right", "justify"],
        "align",
    );
    let valign_field = select_field(
        &ui,
        index,
        "V-align",
        valign,
        &["top", "middle", "bottom"],
        "valign",
    );
    let bold_field = checkbox_field(&ui, index, "Bold", bold, "bold");
    let italic_field = checkbox_field(&ui, index, "Italic", italic, "italic");
    let underline_field = checkbox_field(&ui, index, "Underline", underline, "underline");

    let fill_color = color_value(effective.get("fill"));
    let line_color = color_value(effective.get("line"));
    let line_width = effective
        .get("line")
        .and_then(|line| line.get("width"))
        .and_then(Json::as_f64)
        .unwrap_or(1.0);

    let ui_fill = ui.clone();
    let fill_field = field(
        "Fill",
        view! {
            <input
                type="text"
                prop:value=fill_color
                placeholder="none"
                on:change=move |event| {
                    let value = input_value(&event).trim().to_string();
                    single_key(
                        &ui_fill,
                        index,
                        "fill",
                        if value.is_empty() { Json::Null } else { json!({"color": value}) },
                        false,
                    );
                }
            />
        }
        .into_any(),
    );

    let line_color_for_field = line_color.clone();
    let ui_line = ui.clone();
    let line_field = field(
        "Line",
        view! {
            <input
                type="text"
                prop:value=line_color_for_field.clone()
                placeholder="none"
                on:change=move |event| {
                    let value = input_value(&event).trim().to_string();
                    single_key(
                        &ui_line,
                        index,
                        "line",
                        if value.is_empty() {
                            Json::Null
                        } else {
                            json!({"color": value, "width": line_width})
                        },
                        false,
                    );
                }
            />
        }
        .into_any(),
    );
    let line_width_field = number_field(
        &ui,
        index,
        "Line width",
        line_width,
        "0.1",
        false,
        apply_line_width,
    );

    let ui_dup = ui.clone();
    let ui_del = ui.clone();
    let ui_front = ui.clone();
    let ui_back = ui.clone();

    view! {
        <div class="inspector-section">
            <h3>{header}</h3>
            {placeholder_note.map(|note| view! { <p class="note">{note}</p> })}
            {is_table.then(|| view! { <p class="note">"Tables can be moved in this phase; table resizing and cell editing are coming next."</p> })}
            {image_note.map(|note| view! { <p class="note">{note}</p> })}
            {shape.image_src.as_ref().map(|_| view! {
                <div class="inline">
                    <button on:click=move |_| crate::toolbar::pick_image()>"Replace image"</button>
                </div>
            })}
        </div>
        <div class="inspector-section">
            <h3>"Geometry"</h3>
            <div class="field-grid">
                {x_field}
                {y_field}
                {w_field}
                {h_field}
                {rotate_field}
            </div>
            <p class="note">"Lengths accept in, cm, mm, pt or %; a bare integer is EMU."</p>
        </div>
        <div class="inspector-section">
            <h3>"Text"</h3>
            {text_section}
        </div>
        <div class="inspector-section">
            <h3>"Text style"</h3>
            <div class="field-grid">
                {font_field}
                {size_field}
                {color_field}
                {align_field}
                {valign_field}
            </div>
            <div class="inline">
                {bold_field}
                {italic_field}
                {underline_field}
            </div>
        </div>
        <div class="inspector-section">
            <h3>"Fill and line"</h3>
            <div class="field-grid">
                {fill_field}
                {line_field}
                {line_width_field}
            </div>
        </div>
        <p class="note">"Values shown are effective. Editing one creates an inline override; styles still apply to everything else."</p>
        <div class="inspector-section">
            <h3>"Actions"</h3>
            <div class="inline wrap">
                <button on:click=move |_| bulk(&ui_dup, "duplicate")>"Duplicate"</button>
                <button on:click=move |_| bulk(&ui_del, "delete")>"Delete"</button>
                <button on:click=move |_| bulk(&ui_front, "front")>"Bring front"</button>
                <button on:click=move |_| bulk(&ui_back, "back")>"Send back"</button>
            </div>
        </div>
    }
    .into_any()
}

#[component]
pub fn Inspector(ui: Ui) -> impl IntoView {
    let ui_body = ui.clone();
    let body = move || {
        let Some(response) = ui_body.slide.get() else {
            return ().into_any();
        };
        let slide = response.slide;
        let selection = ui_body.selection.get();
        let shapes: Vec<ShapeView> = selection
            .iter()
            .filter_map(|index| {
                slide
                    .shapes
                    .iter()
                    .find(|shape| shape.index == *index)
                    .cloned()
            })
            .collect();
        if shapes.is_empty() {
            slide_view(ui_body.clone(), slide)
        } else if shapes.len() > 1 {
            let indices = shapes.iter().map(|shape| shape.index).collect();
            multi_view(ui_body.clone(), indices, shapes.len())
        } else {
            shape_view(ui_body.clone(), shapes[0].clone())
        }
    };

    let folded_attr = ui.clone();
    let fold_click = ui.clone();
    let fold_aria = ui.clone();
    let fold_name = ui.clone();
    let fold_title = ui.clone();
    let fold_label = ui.clone();

    view! {
        <aside
            id="inspector"
            class="panel"
            class:open=move || ui.sheet.get() == Sheet::Inspector
            class:folded=move || folded_attr.inspector_folded()
        >
            <div class="panel-head">
                <button
                    class="panel-fold"
                    type="button"
                    aria-expanded=move || (!fold_aria.inspector_folded()).to_string()
                    aria-label=move || if fold_name.inspector_folded() { "Unfold properties sidebar" } else { "Fold properties sidebar" }
                    title=move || if fold_title.inspector_folded() { "Unfold properties sidebar" } else { "Fold properties sidebar" }
                    on:click=move |_| fold_click.toggle_inspector()
                >{move || if fold_label.inspector_folded() { "‹" } else { "›" }}</button>
                <span>"Properties"</span>
            </div>
            <div id="inspector-body">{body}</div>
        </aside>
    }
}
