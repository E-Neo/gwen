//! Interactive slide canvas: selection, manipulation, pan/zoom, and touch gestures.

use gloo_timers::future::TimeoutFuture;
use gwen_editor_core::{Action, ShapeView};
use leptos::prelude::*;
use serde_json::Value as Json;
use wasm_bindgen::JsCast;
use web_sys::{Element, FocusEvent, HtmlElement, HtmlTextAreaElement, PointerEvent};

use crate::geometry::{
    Guide, GuideAxis, Rect, clamp, marquee_hits, resize_rect, selection_bounds, snap_move,
    snap_resize, snap_targets_x, snap_targets_y,
};
use crate::state::{
    ActionOpts, DragState, LONG_PRESS_MS, MOUSE_DRAG_THRESHOLD_PX, MarqueeState, MoveDrag,
    PanSample, PanState, PinchState, Preview, ResizeDrag, RotateDrag, StagePoint,
    TOUCH_DRAG_THRESHOLD_PX, TextEdit, TouchGesture, Ui, apply_action, close_text_editor,
    element_by_id, fine_pointer, now, reduced_motion,
};

fn stage_element() -> Option<HtmlElement> {
    element_by_id::<HtmlElement>("stage")
}

fn wrap_element() -> Option<HtmlElement> {
    element_by_id::<HtmlElement>("stage-wrap")
}

fn stage_rect() -> Option<web_sys::DomRect> {
    stage_element().map(|stage| stage.get_bounding_client_rect())
}

fn set_pointer_capture(pointer_id: i32) {
    if let Some(stage) = stage_element() {
        let _ = stage.set_pointer_capture(pointer_id);
    }
}

fn capture_all_pointers(ui: &Ui) {
    let ids: Vec<i32> = ui.interaction.borrow().pointers.keys().copied().collect();
    if let Some(stage) = stage_element() {
        for id in ids {
            let _ = stage.set_pointer_capture(id);
        }
    }
}

pub fn relayout(ui: &Ui) {
    let Some(slide) = ui.slide.get_untracked() else {
        return;
    };
    let Some(wrap) = wrap_element() else {
        return;
    };
    let compact = web_sys::window()
        .and_then(|window| window.match_media("(max-width: 700px)").ok().flatten())
        .map(|query| query.matches())
        .unwrap_or(false);
    let padding = if compact { 16.0 } else { 32.0 };
    let available_w = (wrap.client_width() as f64 - padding).max(120.0);
    let available_h = (wrap.client_height() as f64 - padding).max(120.0);
    let width = slide.slide.width.max(0.1);
    let height = slide.slide.height.max(0.1);
    let fit = (available_w / width).min(available_h / height);
    let zoom = ui.zoom.get_untracked();
    ui.fit_scale.set(fit);
    ui.scale.set(fit * zoom);
}

pub fn center_stage_scroll(ui: &Ui) {
    let _ = ui;
    if let Some(wrap) = wrap_element() {
        let left = (wrap.scroll_width() - wrap.client_width()).max(0) / 2;
        let top = (wrap.scroll_height() - wrap.client_height()).max(0) / 2;
        wrap.set_scroll_left(left);
        wrap.set_scroll_top(top);
    }
}

pub fn zoom_by(ui: &Ui, factor: f64) {
    let zoom = clamp(ui.zoom.get_untracked() * factor, 0.25, 4.0);
    ui.zoom.set(zoom);
    ui.scale.set(ui.fit_scale.get_untracked() * zoom);
    let ui = ui.clone();
    leptos::task::spawn_local(async move {
        TimeoutFuture::new(0).await;
        center_stage_scroll(&ui);
    });
}

pub fn reset_zoom(ui: &Ui) {
    ui.zoom.set(1.0);
    ui.scale.set(ui.fit_scale.get_untracked());
    let ui = ui.clone();
    leptos::task::spawn_local(async move {
        TimeoutFuture::new(0).await;
        center_stage_scroll(&ui);
    });
}

fn stage_point_with_scale(ui: &Ui, event: &PointerEvent) -> StagePoint {
    let scale = ui.scale.get_untracked().max(0.0001);
    let (left, top) = stage_rect()
        .map(|rect| (rect.left(), rect.top()))
        .unwrap_or((0.0, 0.0));
    let px = event.client_x() as f64 - left;
    let py = event.client_y() as f64 - top;
    StagePoint {
        x: px / scale,
        y: py / scale,
        px,
        py,
    }
}

fn shape_by_index(ui: &Ui, index: usize) -> Option<ShapeView> {
    ui.slide.get_untracked().and_then(|slide| {
        slide
            .slide
            .shapes
            .into_iter()
            .find(|shape| shape.index == index)
    })
}

fn select_shape(ui: &Ui, index: usize, additive: bool) {
    let multi = ui.multi.get_untracked();
    if additive || multi {
        let mut selection = ui.selection.get_untracked();
        if let Some(position) = selection.iter().position(|&value| value == index) {
            selection.remove(position);
        } else {
            selection.push(index);
        }
        ui.selection.set(selection);
    } else {
        ui.selection.set(vec![index]);
    }
}

fn clear_selection(ui: &Ui) {
    ui.selection.set(Vec::new());
}

pub fn begin_text(ui: &Ui, index: usize) {
    let Some(shape) = shape_by_index(ui, index) else {
        return;
    };
    if !shape.paragraphs.is_empty() {
        ui.toast("This shape uses paragraphs; edit them in Properties.", true);
        return;
    }
    if shape.kind == "image" || shape.kind == "table" {
        ui.toast("Only text and shape objects can hold text.", true);
        return;
    }
    let value = shape.text.unwrap_or_default();
    ui.text_edit.set(Some(TextEdit {
        index,
        original: value.clone(),
    }));
    let ui = ui.clone();
    leptos::task::spawn_local(async move {
        TimeoutFuture::new(0).await;
        if let Some(input) = element_by_id::<HtmlTextAreaElement>("text-input") {
            input.set_value(&value);
            let _ = input.focus();
            let length = input.value().chars().count() as u32;
            let _ = input.set_selection_range(length, length);
        }
        if let Some(editor) = element_by_id::<HtmlElement>("text-editor") {
            editor.scroll_into_view();
        }
        ui.close_sheets();
    });
}

fn cancel_drag_only(ui: &Ui) {
    {
        let mut interaction = ui.interaction.borrow_mut();
        interaction.touch = None;
        interaction.drag = None;
        interaction.marquee = None;
        interaction.gesture_version = interaction.gesture_version.wrapping_add(1);
    }
    ui.preview.set(None);
    ui.guides.set(Vec::new());
    ui.marquee.set(None);
}

fn cancel_pan(ui: &Ui) {
    let mut interaction = ui.interaction.borrow_mut();
    interaction.pan = None;
    interaction.flinging = false;
    interaction.fling_version = interaction.fling_version.wrapping_add(1);
}

fn cancel_all_gestures(ui: &Ui) {
    cancel_drag_only(ui);
    cancel_pan(ui);
}

fn start_marquee(ui: &Ui, pointer_id: i32, start: StagePoint) {
    {
        let mut interaction = ui.interaction.borrow_mut();
        interaction.marquee = Some(MarqueeState {
            start_x: start.x,
            start_y: start.y,
            end_x: start.x,
            end_y: start.y,
        });
    }
    ui.marquee.set(Some(Rect {
        x: start.x,
        y: start.y,
        w: 0.0,
        h: 0.0,
    }));
    set_pointer_capture(pointer_id);
}

fn start_touch_gesture(ui: &Ui, event: &PointerEvent, index: Option<usize>) {
    {
        let mut interaction = ui.interaction.borrow_mut();
        interaction.gesture_version = interaction.gesture_version.wrapping_add(1);
    }
    let point = stage_point_with_scale(ui, event);
    let selection = ui.selection.get_untracked();
    let was_selected = index.is_some_and(|idx| selection.contains(&idx));
    let timestamp = now();
    let pending_text = index.filter(|&idx| {
        ui.interaction
            .borrow()
            .last_tap
            .map(|(last_index, time)| last_index == idx && timestamp - time < 350.0)
            .unwrap_or(false)
    });
    if pending_text.is_some() {
        ui.interaction.borrow_mut().last_tap = None;
    }
    let movable = index
        .and_then(|idx| shape_by_index(ui, idx))
        .map(|shape| !shape.move_locked)
        .unwrap_or(false);
    let mut interaction = ui.interaction.borrow_mut();
    let version = interaction.gesture_version;
    let multi = ui.multi.get_untracked();
    interaction.touch = Some(TouchGesture {
        pointer_id: event.pointer_id(),
        start: point,
        index,
        was_selected,
        multi,
        movable,
        pending_text,
        long_press_version: version,
    });
    drop(interaction);
    set_pointer_capture(event.pointer_id());

    if !was_selected {
        let ui = ui.clone();
        let pointer_id = event.pointer_id();
        leptos::task::spawn_local(async move {
            TimeoutFuture::new(LONG_PRESS_MS).await;
            let start = {
                let mut interaction = ui.interaction.borrow_mut();
                let Some(touch) = interaction.touch.as_ref() else {
                    return;
                };
                if touch.pointer_id != pointer_id
                    || touch.long_press_version != version
                    || touch.was_selected
                {
                    return;
                }
                let start = touch.start;
                interaction.touch = None;
                interaction.last_tap = None;
                start
            };
            start_marquee(&ui, pointer_id, start);
        });
    }
}

fn start_move(
    ui: &Ui,
    index: usize,
    event: &PointerEvent,
    pending_text: Option<usize>,
    pending_toggle: Option<usize>,
    armed: bool,
) -> bool {
    let Some(slide) = ui.slide.get_untracked() else {
        return false;
    };
    let selection = ui.selection.get_untracked();
    let indices = if ui.multi.get_untracked() || selection.contains(&index) {
        selection
    } else {
        vec![index]
    };
    if indices.is_empty() {
        return false;
    }
    let shapes: Vec<ShapeView> = indices
        .iter()
        .filter_map(|&idx| {
            slide
                .slide
                .shapes
                .iter()
                .find(|shape| shape.index == idx)
                .cloned()
        })
        .collect();
    if shapes.len() != indices.len() {
        return false;
    }
    if shapes.iter().any(|shape| shape.move_locked) {
        ui.toast(
            "Placeholder geometry comes from the master and cannot be moved.",
            true,
        );
        return false;
    }
    let Some(bounds) = selection_bounds(&shapes.iter().collect::<Vec<_>>()) else {
        return false;
    };
    let start = stage_point_with_scale(ui, event);
    let targets_x = snap_targets_x(&slide.slide, &indices);
    let targets_y = snap_targets_y(&slide.slide, &indices);
    let mut interaction = ui.interaction.borrow_mut();
    let drag = MoveDrag {
        start,
        indices: indices.clone(),
        bounds,
        dx: 0.0,
        dy: 0.0,
        moved: false,
        armed,
        pointer_type: event.pointer_type(),
        pending_text,
        pending_toggle,
        targets_x,
        targets_y,
    };
    interaction.drag = Some(DragState::Move(drag));
    drop(interaction);
    ui.preview.set(Some(Preview::Move {
        indices,
        dx: 0.0,
        dy: 0.0,
    }));
    set_pointer_capture(event.pointer_id());
    true
}

fn begin_move_or_tap(
    ui: &Ui,
    index: usize,
    event: &PointerEvent,
    pending_text: Option<usize>,
    pending_toggle: Option<usize>,
) {
    if start_move(ui, index, event, pending_text, pending_toggle, false) {
        return;
    }
    if let Some(text) = pending_text {
        begin_text(ui, text);
    } else if let Some(toggle) = pending_toggle {
        select_shape(ui, toggle, true);
    }
}

fn start_resize(ui: &Ui, index: usize, handle: &str, event: &PointerEvent) {
    let Some(shape) = shape_by_index(ui, index) else {
        return;
    };
    if shape.resize_locked || shape.rotate.abs() > 1e-6 {
        return;
    }
    let Some(slide) = ui.slide.get_untracked() else {
        return;
    };
    let selection = vec![index];
    let targets_x = snap_targets_x(&slide.slide, &selection);
    let targets_y = snap_targets_y(&slide.slide, &selection);
    let drag = ResizeDrag {
        index,
        handle: handle.to_string(),
        start: stage_point_with_scale(ui, event),
        original: Rect {
            x: shape.x,
            y: shape.y,
            w: shape.w,
            h: shape.h,
        },
        rect: None,
        targets_x,
        targets_y,
    };
    ui.interaction.borrow_mut().drag = Some(DragState::Resize(drag));
    set_pointer_capture(event.pointer_id());
}

fn start_rotate(ui: &Ui, index: usize, event: &PointerEvent) {
    let Some(shape) = shape_by_index(ui, index) else {
        return;
    };
    if shape.move_locked || shape.kind == "table" {
        return;
    }
    let center = (shape.x + shape.w / 2.0, shape.y + shape.h / 2.0);
    let start = stage_point_with_scale(ui, event);
    let start_angle = (start.y - center.1).atan2(start.x - center.0).to_degrees() + 90.0;
    let original = shape.rotate;
    let drag = RotateDrag {
        index,
        center,
        angle_offset: original - start_angle,
        rotate: Some(original),
    };
    ui.interaction.borrow_mut().drag = Some(DragState::Rotate(drag));
    set_pointer_capture(event.pointer_id());
}

fn start_pinch(ui: &Ui) {
    let points: Vec<(f64, f64)> = ui
        .interaction
        .borrow()
        .pointers
        .values()
        .take(2)
        .copied()
        .collect();
    if points.len() < 2 {
        return;
    }
    let distance = ((points[0].0 - points[1].0).powi(2) + (points[0].1 - points[1].1).powi(2))
        .sqrt()
        .max(1.0);
    let center_x = (points[0].0 + points[1].0) / 2.0;
    let center_y = (points[0].1 + points[1].1) / 2.0;
    let scale = ui.scale.get_untracked();
    let (left, top) = stage_rect()
        .map(|rect| (rect.left(), rect.top()))
        .unwrap_or((0.0, 0.0));
    let pinch = PinchState {
        start_distance: distance,
        start_zoom: ui.zoom.get_untracked(),
        anchor_x: (center_x - left) / scale,
        anchor_y: (center_y - top) / scale,
    };
    ui.interaction.borrow_mut().pinch = Some(pinch);
}

fn move_pinch(ui: &Ui) {
    let points: Vec<(f64, f64)> = ui
        .interaction
        .borrow()
        .pointers
        .values()
        .take(2)
        .copied()
        .collect();
    if points.len() < 2 {
        return;
    }
    let Some(pinch) = ui.interaction.borrow().pinch.clone() else {
        return;
    };
    let distance =
        ((points[0].0 - points[1].0).powi(2) + (points[0].1 - points[1].1).powi(2)).sqrt();
    let zoom = clamp(
        pinch.start_zoom * distance / pinch.start_distance,
        0.25,
        4.0,
    );
    let fit = ui.fit_scale.get_untracked();
    if (zoom - ui.zoom.get_untracked()).abs() >= 0.005 {
        ui.zoom.set(zoom);
        ui.scale.set(fit * zoom);
        if let Some(editor) = element_by_id::<HtmlElement>("stage") {
            let _ = editor;
        }
    }
    let scale = fit * zoom;
    let center_x = (points[0].0 + points[1].0) / 2.0;
    let center_y = (points[0].1 + points[1].1) / 2.0;
    if let Some(wrap) = wrap_element()
        && let Some(rect) = stage_rect()
    {
        let target_left = center_x - pinch.anchor_x * scale;
        let target_top = center_y - pinch.anchor_y * scale;
        let left = wrap.scroll_left() as f64 + (rect.left() - target_left);
        let top = wrap.scroll_top() as f64 + (rect.top() - target_top);
        wrap.set_scroll_left(left.max(0.0) as i32);
        wrap.set_scroll_top(top.max(0.0) as i32);
    }
    relayout(ui);
}

fn start_pan(ui: &Ui, event: &PointerEvent) {
    cancel_pan(ui);
    let Some(wrap) = wrap_element() else {
        return;
    };
    let left = wrap.scroll_left() as f64;
    let top = wrap.scroll_top() as f64;
    ui.interaction.borrow_mut().pan = Some(PanState {
        start_x: event.client_x() as f64,
        start_y: event.client_y() as f64,
        left,
        top,
        target_left: left,
        target_top: top,
        samples: vec![PanSample {
            t: now(),
            x: event.client_x() as f64,
            y: event.client_y() as f64,
        }],
    });
}

fn move_pan(ui: &Ui, event: &PointerEvent) {
    let Some(wrap) = wrap_element() else {
        return;
    };
    let x = event.client_x() as f64;
    let y = event.client_y() as f64;
    let mut interaction = ui.interaction.borrow_mut();
    let Some(pan) = interaction.pan.as_mut() else {
        return;
    };
    pan.target_left = pan.left - (x - pan.start_x);
    pan.target_top = pan.top - (y - pan.start_y);
    pan.samples.push(PanSample { t: now(), x, y });
    if pan.samples.len() > 10 {
        pan.samples.remove(0);
    }
    let left = pan.target_left;
    let top = pan.target_top;
    drop(interaction);
    wrap.set_scroll_left(left.max(0.0) as i32);
    wrap.set_scroll_top(top.max(0.0) as i32);
}

fn end_pan(ui: &Ui) {
    let pan = ui.interaction.borrow_mut().pan.take();
    let Some(pan) = pan else {
        return;
    };
    if let Some(wrap) = wrap_element() {
        wrap.set_scroll_left(pan.target_left.max(0.0) as i32);
        wrap.set_scroll_top(pan.target_top.max(0.0) as i32);
    }
    let timestamp = now();
    let recent: Vec<&PanSample> = pan
        .samples
        .iter()
        .filter(|sample| timestamp - sample.t <= 100.0)
        .collect();
    let samples: Vec<&PanSample> = if recent.len() >= 2 {
        recent
    } else {
        pan.samples
            .iter()
            .rev()
            .take(2)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect()
    };
    let mut vx = 0.0;
    let mut vy = 0.0;
    if let (Some(first), Some(last)) = (samples.first(), samples.last())
        && last.t > first.t
        && timestamp - last.t <= 80.0
    {
        vx = clamp((last.x - first.x) / (last.t - first.t), -3.0, 3.0);
        vy = clamp((last.y - first.y) / (last.t - first.t), -3.0, 3.0);
    }
    if reduced_motion() || (vx.abs() <= 0.05 && vy.abs() <= 0.05) {
        return;
    }
    let version = {
        let mut interaction = ui.interaction.borrow_mut();
        interaction.fling_version = interaction.fling_version.wrapping_add(1);
        interaction.flinging = true;
        interaction.fling_version
    };
    let ui = ui.clone();
    leptos::task::spawn_local(async move {
        let mut vx = -vx;
        let mut vy = -vy;
        let mut last = now();
        loop {
            TimeoutFuture::new(16).await;
            if ui.interaction.borrow().fling_version != version {
                return;
            }
            let Some(wrap) = wrap_element() else {
                ui.interaction.borrow_mut().flinging = false;
                return;
            };
            let timestamp = now();
            let dt = (timestamp - last).clamp(1.0, 50.0);
            last = timestamp;
            let left = wrap.scroll_left() as f64 + vx * dt;
            let top = wrap.scroll_top() as f64 + vy * dt;
            let max_left = (wrap.scroll_width() - wrap.client_width()).max(0) as f64;
            let max_top = (wrap.scroll_height() - wrap.client_height()).max(0) as f64;
            if max_left == 0.0 || left <= 0.0 || left >= max_left {
                vx = 0.0;
            }
            if max_top == 0.0 || top <= 0.0 || top >= max_top {
                vy = 0.0;
            }
            wrap.set_scroll_left(clamp(left, 0.0, max_left) as i32);
            wrap.set_scroll_top(clamp(top, 0.0, max_top) as i32);
            let decay = 0.92_f64.powf(dt / 16.7);
            vx *= decay;
            vy *= decay;
            if vx.abs() < 0.02 && vy.abs() < 0.02 {
                ui.interaction.borrow_mut().flinging = false;
                return;
            }
        }
    });
}

fn pointer_down(ui: &Ui, event: &PointerEvent) {
    if event.button() != 0 {
        return;
    }
    cancel_pan(ui);
    let pointer_type = event.pointer_type();
    if pointer_type == "touch" {
        let mut interaction = ui.interaction.borrow_mut();
        interaction.pointers.insert(
            event.pointer_id(),
            (event.client_x() as f64, event.client_y() as f64),
        );
        let count = interaction.pointers.len();
        drop(interaction);
        if count >= 2 {
            capture_all_pointers(ui);
            if ui.interaction.borrow().pinch.is_none() {
                cancel_drag_only(ui);
                start_pinch(ui);
            }
            return;
        }
    }

    let target = event
        .target()
        .and_then(|target| target.dyn_into::<Element>().ok());
    let Some(target) = target else {
        return;
    };
    if target.closest("#text-editor").ok().flatten().is_some() {
        return;
    }
    if let Some(handle) = target.closest(".handle").ok().flatten() {
        event.prevent_default();
        event.stop_propagation();
        let index = handle
            .get_attribute("data-index")
            .and_then(|value| value.parse::<usize>().ok());
        let handle_name = handle.get_attribute("data-handle").unwrap_or_default();
        if let Some(index) = index {
            if handle_name == "rotate" {
                start_rotate(ui, index, event);
            } else {
                start_resize(ui, index, &handle_name, event);
            }
        }
        return;
    }

    if target.id() == "stage-wrap"
        && let Some(wrap) = wrap_element()
    {
        let rect = wrap.get_bounding_client_rect();
        if event.client_x() as f64 - rect.left() >= wrap.client_width() as f64
            || event.client_y() as f64 - rect.top() >= wrap.client_height() as f64
        {
            return;
        }
    }

    let box_element = target.closest(".shape-box").ok().flatten();
    let empty = box_element.is_none()
        && matches!(
            target.id().as_str(),
            "stage-wrap" | "stage-canvas" | "stage" | "shape-layer" | "slide-image"
        );

    if pointer_type == "touch" {
        if let Some(shape_box) = box_element {
            event.prevent_default();
            let index = shape_box
                .get_attribute("data-index")
                .and_then(|value| value.parse::<usize>().ok());
            start_touch_gesture(ui, event, index);
        } else if empty {
            event.prevent_default();
            ui.interaction.borrow_mut().last_tap = None;
            start_touch_gesture(ui, event, None);
        }
        return;
    }

    if let Some(shape_box) = box_element {
        event.prevent_default();
        let Some(index) = shape_box
            .get_attribute("data-index")
            .and_then(|value| value.parse::<usize>().ok())
        else {
            return;
        };
        let additive = event.shift_key();
        let was_selected = ui.selection.get_untracked().contains(&index);
        if additive {
            select_shape(ui, index, true);
            return;
        }
        if ui.multi.get_untracked() {
            if !was_selected {
                select_shape(ui, index, true);
                return;
            }
            begin_move_or_tap(ui, index, event, None, Some(index));
            return;
        }
        if !was_selected {
            select_shape(ui, index, false);
            return;
        }
        let movable = shape_by_index(ui, index)
            .map(|shape| !shape.move_locked)
            .unwrap_or(false);
        if movable {
            begin_move_or_tap(ui, index, event, None, None);
        }
        return;
    }
    if empty {
        event.prevent_default();
        ui.interaction.borrow_mut().last_tap = None;
        clear_selection(ui);
        start_marquee(ui, event.pointer_id(), stage_point_with_scale(ui, event));
    }
}

fn pointer_move(ui: &Ui, event: &PointerEvent) {
    let pointer_type = event.pointer_type();
    if pointer_type == "touch" {
        let mut interaction = ui.interaction.borrow_mut();
        if let std::collections::hash_map::Entry::Occupied(mut e) =
            interaction.pointers.entry(event.pointer_id())
        {
            e.insert((event.client_x() as f64, event.client_y() as f64));
            let pinching = interaction.pinch.is_some();
            drop(interaction);
            if pinching {
                move_pinch(ui);
                return;
            }
        }
    }

    let touch_candidate = {
        let interaction = ui.interaction.borrow();
        interaction
            .touch
            .as_ref()
            .filter(|touch| touch.pointer_id == event.pointer_id())
            .cloned()
    };
    if let Some(gesture) = touch_candidate {
        let point = stage_point_with_scale(ui, event);
        let distance =
            ((point.px - gesture.start.px).powi(2) + (point.py - gesture.start.py).powi(2)).sqrt();
        if distance < TOUCH_DRAG_THRESHOLD_PX {
            return;
        }
        ui.interaction.borrow_mut().touch = None;
        ui.interaction.borrow_mut().last_tap = None;
        ui.interaction.borrow_mut().gesture_version += 1;
        if let Some(index) = gesture.index
            && gesture.was_selected
            && gesture.movable
            && start_move(ui, index, event, None, None, true)
        {
            return;
        }
        start_pan(ui, event);
        return;
    }

    let has_drag = ui.interaction.borrow().drag.is_some();
    let has_pan = ui.interaction.borrow().pan.is_some();
    let has_marquee = ui.interaction.borrow().marquee.is_some();
    if has_drag {
        move_drag(ui, event);
    } else if has_pan {
        move_pan(ui, event);
    } else if has_marquee {
        move_marquee(ui, event);
    }
}

fn move_marquee(ui: &Ui, event: &PointerEvent) {
    let point = stage_point_with_scale(ui, event);
    let mut interaction = ui.interaction.borrow_mut();
    let Some(marquee) = interaction.marquee.as_mut() else {
        return;
    };
    marquee.end_x = point.x;
    marquee.end_y = point.y;
    let rect = Rect {
        x: marquee.start_x.min(marquee.end_x),
        y: marquee.start_y.min(marquee.end_y),
        w: (marquee.start_x - marquee.end_x).abs(),
        h: (marquee.start_y - marquee.end_y).abs(),
    };
    drop(interaction);
    ui.marquee.set(Some(rect));
}

fn end_marquee(ui: &Ui) {
    let marquee = ui.interaction.borrow_mut().marquee.take();
    ui.marquee.set(None);
    let Some(marquee) = marquee else {
        return;
    };
    let Some(slide) = ui.slide.get_untracked() else {
        return;
    };
    let hits = marquee_hits(
        &slide.slide.shapes,
        (marquee.start_x, marquee.start_y),
        (marquee.end_x, marquee.end_y),
    );
    ui.selection.set(hits);
}

fn move_drag(ui: &Ui, event: &PointerEvent) {
    let point = stage_point_with_scale(ui, event);
    let alt = event.alt_key();
    let shift = event.shift_key();
    let scale = ui.scale.get_untracked();
    let threshold = 7.0 / scale;

    let mut guides: Vec<Guide> = Vec::new();
    let mut interaction = ui.interaction.borrow_mut();
    let Some(drag) = interaction.drag.as_mut() else {
        return;
    };
    let preview: Preview = match drag {
        DragState::Move(drag) => {
            if !drag.armed {
                let threshold_px = if drag.pointer_type == "touch" {
                    TOUCH_DRAG_THRESHOLD_PX
                } else {
                    MOUSE_DRAG_THRESHOLD_PX
                };
                let distance = ((point.px - drag.start.px).powi(2)
                    + (point.py - drag.start.py).powi(2))
                .sqrt();
                if distance < threshold_px {
                    return;
                }
                drag.armed = true;
                drag.start = point;
                let indices = drag.indices.clone();
                drop(interaction);
                ui.preview.set(Some(Preview::Move {
                    indices,
                    dx: 0.0,
                    dy: 0.0,
                }));
                return;
            }
            let mut dx = point.x - drag.start.x;
            let mut dy = point.y - drag.start.y;
            if !alt {
                let (sx, sy, found) = snap_move(
                    drag.bounds,
                    dx,
                    dy,
                    &drag.targets_x,
                    &drag.targets_y,
                    threshold,
                );
                dx = sx;
                dy = sy;
                guides = found;
            }
            drag.moved = drag.moved || dx.abs() > 1e-6 || dy.abs() > 1e-6;
            drag.dx = dx;
            drag.dy = dy;
            Preview::Move {
                indices: drag.indices.clone(),
                dx,
                dy,
            }
        }
        DragState::Resize(drag) => {
            let dx = point.x - drag.start.x;
            let dy = point.y - drag.start.y;
            let mut rect = resize_rect(drag.original, dx, dy, &drag.handle);
            if !alt {
                let (snapped, found) = snap_resize(
                    rect,
                    &drag.handle,
                    &drag.targets_x,
                    &drag.targets_y,
                    threshold,
                );
                rect = snapped;
                guides = found;
            }
            drag.rect = Some(rect);
            Preview::Resize {
                index: drag.index,
                rect,
            }
        }
        DragState::Rotate(drag) => {
            let angle = (point.y - drag.center.1)
                .atan2(point.x - drag.center.0)
                .to_degrees()
                + 90.0;
            let mut rotate = angle + drag.angle_offset;
            if shift {
                rotate = (rotate / 15.0).round() * 15.0;
            }
            drag.rotate = Some(rotate);
            Preview::Rotate {
                index: drag.index,
                rotate,
            }
        }
    };
    drop(interaction);
    ui.preview.set(Some(preview));
    ui.guides.set(guides);
}

fn end_drag(ui: &Ui) {
    let drag = ui.interaction.borrow_mut().drag.take();
    ui.preview.set(None);
    ui.guides.set(Vec::new());
    let Some(drag) = drag else {
        return;
    };
    match drag {
        DragState::Move(drag) => {
            if drag.moved {
                apply_action(
                    ui,
                    Action::Move {
                        slide: ui.current.get_untracked(),
                        indices: drag.indices,
                        dx: drag.dx,
                        dy: drag.dy,
                    },
                    ActionOpts::keep_selection(),
                );
            } else if !drag.armed {
                if let Some(index) = drag.pending_text {
                    begin_text(ui, index);
                } else if let Some(index) = drag.pending_toggle {
                    select_shape(ui, index, true);
                }
            }
        }
        DragState::Resize(drag) => {
            if let Some(rect) = drag.rect {
                apply_action(
                    ui,
                    Action::Resize {
                        slide: ui.current.get_untracked(),
                        index: drag.index,
                        x: rect.x,
                        y: rect.y,
                        w: rect.w,
                        h: rect.h,
                    },
                    ActionOpts::keep_selection(),
                );
            }
        }
        DragState::Rotate(drag) => {
            if let Some(rotate) = drag.rotate {
                let mut keys = std::collections::BTreeMap::new();
                keys.insert(
                    "rotate".to_string(),
                    Json::from((rotate * 10.0).round() / 10.0),
                );
                apply_action(
                    ui,
                    Action::SetShape {
                        slide: ui.current.get_untracked(),
                        index: drag.index,
                        keys,
                    },
                    ActionOpts::keep_selection(),
                );
            }
        }
    }
}

fn pointer_up(ui: &Ui, event: &PointerEvent) {
    if event.pointer_type() == "touch" {
        let mut interaction = ui.interaction.borrow_mut();
        interaction.pointers.remove(&event.pointer_id());
        if interaction.pointers.len() < 2 {
            interaction.pinch = None;
        }
    }
    let touch = {
        let mut interaction = ui.interaction.borrow_mut();
        if interaction
            .touch
            .as_ref()
            .is_some_and(|touch| touch.pointer_id == event.pointer_id())
        {
            interaction.touch.take()
        } else {
            None
        }
    };
    if let Some(gesture) = touch {
        ui.interaction.borrow_mut().gesture_version += 1;
        if gesture.index.is_none() {
            ui.interaction.borrow_mut().last_tap = None;
            clear_selection(ui);
            return;
        }
        let index = gesture.index.unwrap();
        if let Some(text_index) = gesture.pending_text {
            ui.interaction.borrow_mut().last_tap = None;
            begin_text(ui, text_index);
            return;
        }
        if gesture.multi {
            ui.interaction.borrow_mut().last_tap = None;
            select_shape(ui, index, true);
            return;
        }
        ui.interaction.borrow_mut().last_tap = Some((index, now()));
        select_shape(ui, index, false);
        return;
    }
    let has_drag = ui.interaction.borrow().drag.is_some();
    let has_pan = ui.interaction.borrow().pan.is_some();
    let has_marquee = ui.interaction.borrow().marquee.is_some();
    if has_drag {
        end_drag(ui);
    } else if has_pan {
        end_pan(ui);
    } else if has_marquee {
        end_marquee(ui);
    }
}

fn pointer_cancel(ui: &Ui, event: &PointerEvent) {
    {
        let mut interaction = ui.interaction.borrow_mut();
        interaction.pointers.remove(&event.pointer_id());
        if interaction.pointers.len() < 2 {
            interaction.pinch = None;
        }
    }
    cancel_all_gestures(ui);
}

fn context_menu(ui: &Ui, event: &web_sys::MouseEvent) {
    let target = event
        .target()
        .and_then(|target| target.dyn_into::<Element>().ok());
    let Some(target) = target else {
        return;
    };
    if target.closest("#text-editor").ok().flatten().is_some() {
        return;
    }
    if let Some(shape_box) = target.closest(".shape-box").ok().flatten() {
        event.prevent_default();
        if let Some(index) = shape_box
            .get_attribute("data-index")
            .and_then(|value| value.parse::<usize>().ok())
        {
            select_shape(ui, index, event.shift_key());
        }
    } else if ui.interaction.borrow().is_active() {
        event.prevent_default();
    }
}

fn double_click(ui: &Ui, event: &web_sys::MouseEvent) {
    let target = event
        .target()
        .and_then(|target| target.dyn_into::<Element>().ok());
    let Some(target) = target else {
        return;
    };
    if let Some(shape_box) = target.closest(".shape-box").ok().flatten()
        && let Some(index) = shape_box
            .get_attribute("data-index")
            .and_then(|value| value.parse::<usize>().ok())
    {
        begin_text(ui, index);
    }
}

fn geometry_for_shape(
    shape: &ShapeView,
    preview: Option<&Preview>,
    selection: &[usize],
) -> (f64, f64, f64, f64, f64) {
    let mut x = shape.x;
    let mut y = shape.y;
    let mut w = shape.w;
    let mut h = shape.h;
    let mut rotate = shape.rotate;
    if let Some(preview) = preview {
        match preview {
            Preview::Move { indices, dx, dy } if indices.contains(&shape.index) => {
                x += dx;
                y += dy;
            }
            Preview::Resize { index, rect } if *index == shape.index => {
                x = rect.x;
                y = rect.y;
                w = rect.w;
                h = rect.h;
            }
            Preview::Rotate {
                index,
                rotate: value,
            } if *index == shape.index => {
                rotate = *value;
            }
            _ => {}
        }
    }
    let _ = selection;
    (x, y, w, h, rotate)
}

#[component]
pub fn Stage(ui: Ui) -> impl IntoView {
    let relayout_ui = ui.clone();
    Effect::new(move |_| {
        let _ = relayout_ui.slide.get();
        let _ = relayout_ui.zoom.get();
        relayout(&relayout_ui);
    });

    let stage_down = ui.clone();
    let stage_move = ui.clone();
    let stage_up = ui.clone();
    let stage_cancel = ui.clone();
    let stage_context = ui.clone();
    let stage_dbl = ui.clone();

    let shapes = {
        let ui = ui.clone();
        move || {
            let Some(slide) = ui.slide.get() else {
                return ().into_any();
            };
            let selection = ui.selection.get();
            let preview = ui.preview.get();
            let scale = ui.scale.get();
            let selected_single = if selection.len() == 1 {
                Some(selection[0])
            } else {
                None
            };
            slide
                .slide
                .shapes
                .into_iter()
                .map(move |shape| {
                    let index = shape.index;
                    let selected = selection.contains(&index);
                    let (x, y, w, h, rotate) =
                        geometry_for_shape(&shape, preview.as_ref(), &selection);
                    let style = format!(
                        "left:{}px;top:{}px;width:{}px;height:{}px;transform:{}",
                        x * scale,
                        y * scale,
                        w * scale,
                        h * scale,
                        if rotate.abs() > 1e-6 {
                            format!("rotate({rotate}deg)")
                        } else {
                            String::new()
                        }
                    );
                    let show_handles = selected_single == Some(index);
                    let handles = if show_handles {
                        let mut items = Vec::new();
                        if !shape.resize_locked && shape.rotate.abs() < 1e-6 {
                            for direction in ["nw", "n", "ne", "e", "se", "s", "sw", "w"] {
                                items.push(view! {
                                    <div
                                        class=format!("handle {direction}")
                                        data-handle=direction
                                        data-index=index.to_string()
                                    ></div>
                                });
                            }
                        }
                        if !shape.move_locked && shape.kind != "table" {
                            items.push(view! {
                                <div
                                    class=String::from("handle rotate")
                                    data-handle="rotate"
                                    data-index=index.to_string()
                                ></div>
                            });
                        }
                        items.into_iter().collect_view().into_any()
                    } else {
                        ().into_any()
                    };
                    let title = if let Some(placeholder) = &shape.placeholder {
                        format!("{} (placeholder {})", shape.ty, placeholder)
                    } else {
                        shape.ty.clone()
                    };
                    view! {
                        <div
                            class="shape-box"
                            class:selected=selected
                            class:locked=shape.move_locked
                            data-index=index.to_string()
                            title=title
                            style=style
                        >
                            {handles}
                        </div>
                    }
                })
                .collect_view()
                .into_any()
        }
    };

    let guides = {
        let ui = ui.clone();
        move || {
            let scale = ui.scale.get();
            ui.guides
                .get()
                .into_iter()
                .map(move |guide| {
                    let (class, style) = match guide.axis {
                        GuideAxis::Vertical => {
                            ("guide v", format!("left:{}px", guide.value * scale))
                        }
                        GuideAxis::Horizontal => {
                            ("guide h", format!("top:{}px", guide.value * scale))
                        }
                    };
                    view! { <div class=class style=style></div> }
                })
                .collect_view()
        }
    };

    let marquee = {
        let ui = ui.clone();
        move || {
            let scale = ui.scale.get();
            ui.marquee.get().map(move |rect| {
                let style = format!(
                    "left:{}px;top:{}px;width:{}px;height:{}px",
                    rect.x * scale,
                    rect.y * scale,
                    rect.w * scale,
                    rect.h * scale
                );
                view! { <div id="marquee" style=style></div> }
            })
        }
    };

    let slide_svg = {
        let ui = ui.clone();
        move || {
            ui.slide
                .get()
                .map(|slide| slide.slide.svg)
                .unwrap_or_default()
        }
    };

    let stage_size = {
        let ui = ui.clone();
        move || {
            let scale = ui.scale.get();
            let Some(slide) = ui.slide.get() else {
                return (0.0, 0.0);
            };
            (slide.slide.width * scale, slide.slide.height * scale)
        }
    };

    let text_editor_style = {
        let ui = ui.clone();
        move || {
            let Some(edit) = ui.text_edit.get() else {
                return String::new();
            };
            let Some(slide) = ui.slide.get() else {
                return String::new();
            };
            let Some(shape) = slide
                .slide
                .shapes
                .iter()
                .find(|shape| shape.index == edit.index)
            else {
                return String::new();
            };
            let scale = ui.scale.get();
            let width = (shape.w * scale).max(160.0);
            let height = (shape.h * scale).max(100.0);
            format!(
                "left:{}px;top:{}px;width:{}px;height:{}px",
                shape.x * scale,
                shape.y * scale,
                width,
                height
            )
        }
    };
    let text_input_style = {
        let ui = ui.clone();
        move || {
            let Some(edit) = ui.text_edit.get() else {
                return String::new();
            };
            let Some(slide) = ui.slide.get() else {
                return String::new();
            };
            let Some(shape) = slide
                .slide
                .shapes
                .iter()
                .find(|shape| shape.index == edit.index)
            else {
                return String::new();
            };
            let scale = ui.scale.get();
            let points = shape
                .effective
                .get("fontSize")
                .and_then(Json::as_f64)
                .unwrap_or(18.0);
            let font_face = shape
                .effective
                .get("fontFace")
                .and_then(Json::as_str)
                .map(|face| format!("\"{face}\", system-ui, sans-serif"))
                .unwrap_or_else(|| "system-ui, sans-serif".into());
            format!(
                "font-size:{}px;font-family:{}",
                (points * scale / 72.0).max(8.0),
                font_face
            )
        }
    };
    let text_done_ui = ui.clone();
    let text_cancel_ui = ui.clone();
    let text_key_done_ui = ui.clone();
    let text_key_cancel_ui = ui.clone();
    let text_blur_ui = ui.clone();
    let text_open = {
        let ui = ui.clone();
        move || ui.text_edit.get().is_some()
    };
    let text_editor = move || {
        if !text_open() {
            return ().into_any();
        }
        let done_ui = text_done_ui.clone();
        let cancel_ui = text_cancel_ui.clone();
        let key_done_ui = text_key_done_ui.clone();
        let key_cancel_ui = text_key_cancel_ui.clone();
        let blur_ui = text_blur_ui.clone();
        view! {
            <div id="text-editor" style=text_editor_style on:pointerdown=move |event: PointerEvent| event.stop_propagation()>
                <textarea
                    id="text-input"
                    spellcheck="false"
                    style=text_input_style
                    on:keydown=move |event: web_sys::KeyboardEvent| {
                        let mod_key = event.ctrl_key() || event.meta_key();
                        if event.key() == "Escape" {
                            event.prevent_default();
                            close_text_editor(&key_cancel_ui, false);
                        } else if event.key() == "Enter" && mod_key {
                            event.prevent_default();
                            close_text_editor(&key_done_ui, true);
                        }
                    }
                    on:blur=move |event: FocusEvent| {
                        if !fine_pointer() {
                            return;
                        }
                        let inside = event
                            .related_target()
                            .and_then(|target| target.dyn_into::<Element>().ok())
                            .and_then(|target| target.closest("#text-editor").ok().flatten())
                            .is_some();
                        if !inside {
                            close_text_editor(&blur_ui, true);
                        }
                    }
                ></textarea>
                <div class="text-bar">
                    <span class="hint">"Markdown · Ctrl/Cmd+Enter to save"</span>
                    <button on:click=move |_| close_text_editor(&cancel_ui, false)>"Cancel"</button>
                    <button class="primary" on:click=move |_| close_text_editor(&done_ui, true)>"Done"</button>
                </div>
            </div>
        }
        .into_any()
    };

    let zoom_ui_minus = ui.clone();
    let zoom_ui_plus = ui.clone();
    let zoom_ui_fit = ui.clone();
    let zoom_label = {
        let ui = ui.clone();
        move || format!("{}%", (ui.zoom.get() * 100.0).round() as i32)
    };

    view! {
        <div
            id="stage-wrap"
            on:pointerdown=move |event: PointerEvent| pointer_down(&stage_down, &event)
            on:pointermove=move |event: PointerEvent| pointer_move(&stage_move, &event)
            on:pointerup=move |event: PointerEvent| pointer_up(&stage_up, &event)
            on:pointercancel=move |event: PointerEvent| pointer_cancel(&stage_cancel, &event)
            on:contextmenu=move |event: web_sys::MouseEvent| context_menu(&stage_context, &event)
            on:dblclick=move |event: web_sys::MouseEvent| double_click(&stage_dbl, &event)
        >
            <div id="stage-canvas">
                <div
                    id="stage"
                    style:width=move || format!("{}px", stage_size().0)
                    style:height=move || format!("{}px", stage_size().1)
                >
                    <div id="slide-image" inner_html=slide_svg></div>
                    <div id="guide-layer">{guides}</div>
                    <div id="shape-layer">{shapes}</div>
                    {marquee}
                    {text_editor}
                </div>
            </div>
            <div id="zoom-bar">
                <button
                    title="Zoom out"
                    on:click=move |_| zoom_by(&zoom_ui_minus, 1.0 / 1.15)
                >"−"</button>
                <span id="zoom-label">{zoom_label}</span>
                <button
                    title="Zoom in"
                    on:click=move |_| zoom_by(&zoom_ui_plus, 1.15)
                >"+"</button>
                <button
                    title="Fit slide"
                    on:click=move |_| reset_zoom(&zoom_ui_fit)
                >"Fit"</button>
            </div>
        </div>
    }
}
