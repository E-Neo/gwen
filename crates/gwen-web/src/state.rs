//! Shared reactive state and API orchestration for the editor.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

use gloo_timers::future::TimeoutFuture;
use gwen_editor_core::{Action, ActionResponse, PresentResponse, ProjectInfo, SlideResponse};
use leptos::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{HtmlElement, HtmlInputElement, HtmlSelectElement, HtmlTextAreaElement};

use crate::api;
use crate::geometry::{Guide, Rect};

pub struct Shared<T>(Arc<Mutex<T>>);

impl<T> Clone for Shared<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T> Shared<T> {
    pub fn new(value: T) -> Self {
        Self(Arc::new(Mutex::new(value)))
    }

    pub fn borrow(&self) -> MutexGuard<'_, T> {
        self.0.lock().unwrap_or_else(|error| error.into_inner())
    }

    pub fn borrow_mut(&self) -> MutexGuard<'_, T> {
        self.0.lock().unwrap_or_else(|error| error.into_inner())
    }
}

pub const MOUSE_DRAG_THRESHOLD_PX: f64 = 6.0;
pub const TOUCH_DRAG_THRESHOLD_PX: f64 = 10.0;
pub const LONG_PRESS_MS: u32 = 450;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sheet {
    None,
    Slides,
    Inspector,
}

#[derive(Debug, Clone)]
pub struct ToastState {
    pub message: String,
    pub error: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct StatusState {
    pub text: String,
    pub error: bool,
}

#[derive(Debug, Clone)]
pub struct PresentationState {
    pub data: PresentResponse,
    pub index: usize,
}

#[derive(Debug, Clone)]
pub struct TextEdit {
    pub index: usize,
    pub original: String,
}

#[derive(Debug, Clone)]
pub struct SlideDragView {
    pub from: usize,
    pub pointer_id: i32,
    pub start_x: f64,
    pub start_y: f64,
    pub start_scroll: i32,
    pub pointer_type: String,
    pub active: bool,
    pub scrolling: bool,
    pub target: Option<usize>,
    pub after: bool,
    pub section: Option<usize>,
    pub version: u64,
}

#[derive(Debug, Clone)]
pub struct SectionDragView {
    pub from: usize,
    pub pointer_id: i32,
    pub start_y: f64,
    pub active: bool,
    pub target: Option<usize>,
    pub after: bool,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct StagePoint {
    pub x: f64,
    pub y: f64,
    pub px: f64,
    pub py: f64,
}

#[derive(Debug, Clone)]
pub enum Preview {
    Move {
        indices: Vec<usize>,
        dx: f64,
        dy: f64,
    },
    Resize {
        index: usize,
        rect: Rect,
    },
    Rotate {
        index: usize,
        rotate: f64,
    },
}

#[derive(Debug, Clone)]
pub struct TouchGesture {
    pub pointer_id: i32,
    pub start: StagePoint,
    pub index: Option<usize>,
    pub was_selected: bool,
    pub multi: bool,
    pub movable: bool,
    pub pending_text: Option<usize>,
    pub long_press_version: u64,
}

#[derive(Debug, Clone)]
pub struct PanSample {
    pub t: f64,
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone)]
pub struct PanState {
    pub start_x: f64,
    pub start_y: f64,
    pub left: f64,
    pub top: f64,
    pub target_left: f64,
    pub target_top: f64,
    pub samples: Vec<PanSample>,
}

#[derive(Debug, Clone)]
pub struct PinchState {
    pub start_distance: f64,
    pub start_zoom: f64,
    pub anchor_x: f64,
    pub anchor_y: f64,
}

#[derive(Debug, Clone)]
pub struct MarqueeState {
    pub start_x: f64,
    pub start_y: f64,
    pub end_x: f64,
    pub end_y: f64,
}

#[derive(Debug, Clone)]
pub struct MoveDrag {
    pub start: StagePoint,
    pub indices: Vec<usize>,
    pub bounds: Rect,
    pub dx: f64,
    pub dy: f64,
    pub moved: bool,
    pub armed: bool,
    pub pointer_type: String,
    pub pending_text: Option<usize>,
    pub pending_toggle: Option<usize>,
    pub targets_x: Vec<f64>,
    pub targets_y: Vec<f64>,
}

#[derive(Debug, Clone)]
pub struct ResizeDrag {
    pub index: usize,
    pub handle: String,
    pub start: StagePoint,
    pub original: Rect,
    pub rect: Option<Rect>,
    pub targets_x: Vec<f64>,
    pub targets_y: Vec<f64>,
}

#[derive(Debug, Clone)]
pub struct RotateDrag {
    pub index: usize,
    pub center: (f64, f64),
    pub angle_offset: f64,
    pub rotate: Option<f64>,
}

#[derive(Debug, Clone)]
pub enum DragState {
    Move(MoveDrag),
    Resize(ResizeDrag),
    Rotate(RotateDrag),
}

#[derive(Default)]
pub struct Interaction {
    pub pointers: HashMap<i32, (f64, f64)>,
    pub touch: Option<TouchGesture>,
    pub drag: Option<DragState>,
    pub pan: Option<PanState>,
    pub pinch: Option<PinchState>,
    pub marquee: Option<MarqueeState>,
    pub last_tap: Option<(usize, f64)>,
    pub gesture_version: u64,
    pub fling_version: u64,
    pub busy: bool,
    pub auto_reload_busy: bool,
    pub poll_busy: bool,
    pub reload_blocked_until: f64,
    pub present_swipe_start: Option<f64>,
    pub flinging: bool,
}

impl Interaction {
    pub fn is_active(&self) -> bool {
        self.touch.is_some()
            || self.drag.is_some()
            || self.pan.is_some()
            || self.pinch.is_some()
            || self.marquee.is_some()
            || self.flinging
            || !self.pointers.is_empty()
    }
}

#[derive(Clone)]
pub struct Ui {
    pub project: RwSignal<Option<ProjectInfo>>,
    pub slide: RwSignal<Option<SlideResponse>>,
    pub current: RwSignal<usize>,
    pub selection: RwSignal<Vec<usize>>,
    pub zoom: RwSignal<f64>,
    pub scale: RwSignal<f64>,
    pub fit_scale: RwSignal<f64>,
    pub multi: RwSignal<bool>,
    pub sheet: RwSignal<Sheet>,
    pub shape_picker: RwSignal<bool>,
    pub presentation: RwSignal<Option<PresentationState>>,
    pub status: RwSignal<StatusState>,
    pub toast: RwSignal<Option<ToastState>>,
    pub preview: RwSignal<Option<Preview>>,
    pub guides: RwSignal<Vec<Guide>>,
    pub marquee: RwSignal<Option<Rect>>,
    pub text_edit: RwSignal<Option<TextEdit>>,
    pub slide_drag: RwSignal<Option<SlideDragView>>,
    pub section_drag: RwSignal<Option<SectionDragView>>,
    pub slide_click_suppress: RwSignal<Option<(usize, f64)>>,
    pub show_slides: RwSignal<bool>,
    pub show_inspector: RwSignal<bool>,
    pub compact_slides: RwSignal<bool>,
    pub compact_inspector: RwSignal<bool>,
    pub interaction: Shared<Interaction>,
    toast_version: Shared<u64>,
}

impl Ui {
    pub fn new() -> Self {
        Self {
            project: RwSignal::new(None),
            slide: RwSignal::new(None),
            current: RwSignal::new(0),
            selection: RwSignal::new(Vec::new()),
            zoom: RwSignal::new(1.0),
            scale: RwSignal::new(1.0),
            fit_scale: RwSignal::new(1.0),
            multi: RwSignal::new(false),
            sheet: RwSignal::new(Sheet::None),
            shape_picker: RwSignal::new(false),
            presentation: RwSignal::new(None),
            status: RwSignal::new(StatusState {
                text: "Saved".into(),
                error: false,
            }),
            toast: RwSignal::new(None),
            preview: RwSignal::new(None),
            guides: RwSignal::new(Vec::new()),
            marquee: RwSignal::new(None),
            text_edit: RwSignal::new(None),
            slide_drag: RwSignal::new(None),
            section_drag: RwSignal::new(None),
            slide_click_suppress: RwSignal::new(None),
            show_slides: RwSignal::new(true),
            show_inspector: RwSignal::new(true),
            compact_slides: RwSignal::new(media_matches("(max-width: 700px)")),
            compact_inspector: RwSignal::new(media_matches("(max-width: 1000px)")),
            interaction: Shared::new(Interaction::default()),
            toast_version: Shared::new(0),
        }
    }

    pub fn set_status(&self, text: &str, error: bool) {
        self.status.set(StatusState {
            text: text.to_string(),
            error,
        });
    }

    pub fn toast(&self, message: impl Into<String>, error: bool) {
        let message = message.into();
        self.toast.set(Some(ToastState { message, error }));
        let version = {
            let mut version = self.toast_version.borrow_mut();
            *version = version.wrapping_add(1);
            *version
        };
        let ui = self.clone();
        leptos::task::spawn_local(async move {
            TimeoutFuture::new(7000).await;
            if *ui.toast_version.borrow() == version {
                ui.toast.set(None);
            }
        });
    }

    pub fn close_sheets(&self) {
        self.sheet.set(Sheet::None);
    }

    pub fn open_sheet(&self, kind: Sheet) {
        let was_open = self.sheet.get_untracked() == kind;
        self.sheet.set(if was_open { Sheet::None } else { kind });
    }

    pub fn refresh_media(&self) {
        let compact_slides = media_matches("(max-width: 700px)");
        let compact_inspector = media_matches("(max-width: 1000px)");
        self.compact_slides.set(compact_slides);
        self.compact_inspector.set(compact_inspector);
        match self.sheet.get_untracked() {
            Sheet::Slides if !compact_slides => self.sheet.set(Sheet::None),
            Sheet::Inspector if !compact_inspector => self.sheet.set(Sheet::None),
            _ => {}
        }
    }

    pub fn slides_folded(&self) -> bool {
        if self.compact_slides.get() {
            self.sheet.get() != Sheet::Slides
        } else {
            !self.show_slides.get()
        }
    }

    pub fn inspector_folded(&self) -> bool {
        if self.compact_inspector.get() {
            self.sheet.get() != Sheet::Inspector
        } else {
            !self.show_inspector.get()
        }
    }

    pub fn toggle_slides(&self) {
        if self.compact_slides.get_untracked() {
            self.open_sheet(Sheet::Slides);
            return;
        }
        let next = !self.show_slides.get_untracked();
        self.show_slides.set(next);
        self.close_sheets();
        self.relayout_after_toggle();
    }

    pub fn toggle_inspector(&self) {
        if self.compact_inspector.get_untracked() {
            self.open_sheet(Sheet::Inspector);
            return;
        }
        let next = !self.show_inspector.get_untracked();
        self.show_inspector.set(next);
        self.close_sheets();
        self.relayout_after_toggle();
    }

    fn relayout_after_toggle(&self) {
        let ui = self.clone();
        leptos::task::spawn_local(async move {
            TimeoutFuture::new(0).await;
            crate::stage::relayout(&ui);
        });
    }
}

fn media_matches(query: &str) -> bool {
    web_sys::window()
        .and_then(|window| window.match_media(query).ok().flatten())
        .map(|media| media.matches())
        .unwrap_or(false)
}

#[derive(Debug, Clone, Copy, Default)]
pub struct ActionOpts {
    pub keep_selection: bool,
    pub keep_sheet: bool,
    pub keep_slide: bool,
}

impl ActionOpts {
    pub fn keep_selection() -> Self {
        Self {
            keep_selection: true,
            ..Self::default()
        }
    }

    pub fn keep_selection_and_sheet() -> Self {
        Self {
            keep_selection: true,
            keep_sheet: true,
            ..Self::default()
        }
    }
}

pub fn now() -> f64 {
    web_sys::window()
        .and_then(|window| window.performance())
        .map(|performance| performance.now())
        .unwrap_or(0.0)
}

pub fn reduced_motion() -> bool {
    web_sys::window()
        .and_then(|window| {
            window
                .match_media("(prefers-reduced-motion: reduce)")
                .ok()
                .flatten()
        })
        .map(|query| query.matches())
        .unwrap_or(false)
}

pub fn fine_pointer() -> bool {
    web_sys::window()
        .and_then(|window| window.match_media("(pointer: fine)").ok().flatten())
        .map(|query| query.matches())
        .unwrap_or(true)
}

pub fn document_is_editing() -> bool {
    web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.active_element())
        .map(|element| {
            matches!(
                element.tag_name().to_ascii_uppercase().as_str(),
                "INPUT" | "TEXTAREA" | "SELECT"
            ) || element
                .dyn_ref::<HtmlElement>()
                .map(|element| element.is_content_editable())
                .unwrap_or(false)
        })
        .unwrap_or(false)
}

pub fn close_text_editor(ui: &Ui, commit: bool) {
    let Some(edit) = ui.text_edit.get_untracked() else {
        return;
    };
    let value = element_by_id::<HtmlTextAreaElement>("text-input")
        .map(|input| input.value())
        .unwrap_or_default();
    ui.text_edit.set(None);
    if commit && value != edit.original {
        apply_action(
            ui,
            Action::SetShape {
                slide: ui.current.get_untracked(),
                index: edit.index,
                keys: [("text".to_string(), serde_json::Value::String(value))]
                    .into_iter()
                    .collect(),
            },
            ActionOpts::keep_selection(),
        );
    }
}

pub fn load_project(
    ui: &Ui,
) -> impl std::future::Future<Output = Result<(), api::ApiError>> + 'static {
    let ui = ui.clone();
    async move {
        let project = api::project().await?;
        let current = ui.current.get_untracked();
        let max = project.slides.len().saturating_sub(1);
        ui.current.set(if project.slides.is_empty() {
            0
        } else {
            current.min(max)
        });
        ui.project.set(Some(project));
        Ok(())
    }
}

pub fn load_slide(
    ui: &Ui,
    index: usize,
    selection: Option<Vec<usize>>,
) -> impl std::future::Future<Output = Result<(), api::ApiError>> + 'static {
    let ui = ui.clone();
    async move {
        let Some(project) = ui.project.get_untracked() else {
            return Ok(());
        };
        if project.slides.is_empty() {
            ui.slide.set(None);
            ui.selection.set(Vec::new());
            return Ok(());
        }
        let index = index.min(project.slides.len() - 1);
        let result = api::slide(index).await?;
        let valid: Vec<usize> = result
            .slide
            .shapes
            .iter()
            .map(|shape| shape.index)
            .collect();
        let selection = selection.unwrap_or_else(|| {
            ui.selection
                .get_untracked()
                .into_iter()
                .filter(|index| valid.contains(index))
                .collect()
        });
        ui.current.set(index);
        ui.selection.set(selection);
        ui.slide.set(Some(result));
        ui.preview.set(None);
        ui.guides.set(Vec::new());
        ui.marquee.set(None);
        Ok(())
    }
}

pub fn select_slide(ui: &Ui, index: usize) {
    let ui = ui.clone();
    leptos::task::spawn_local(async move {
        close_text_editor(&ui, false);
        ui.close_sheets();
        if let Err(error) = load_slide(&ui, index, Some(Vec::new())).await {
            ui.set_status("Error", true);
            ui.toast(error.message, true);
        } else {
            let ui = ui.clone();
            leptos::task::spawn_local(async move {
                TimeoutFuture::new(0).await;
                crate::stage::relayout(&ui);
                crate::stage::center_stage_scroll(&ui);
            });
        }
    });
}

pub fn apply_action(ui: &Ui, action: Action, opts: ActionOpts) {
    let ui = ui.clone();
    leptos::task::spawn_local(async move {
        do_action(&ui, action, opts).await;
    });
}

async fn do_action(ui: &Ui, action: Action, opts: ActionOpts) {
    close_text_editor(ui, false);
    if !opts.keep_sheet {
        ui.close_sheets();
    }
    let previous_file = current_file(ui);
    ui.interaction.borrow_mut().busy = true;
    ui.set_status("Saving...", false);
    match api::action(&action).await {
        Ok(result) => {
            finish_response(ui, result, opts, previous_file).await;
        }
        Err(error) => {
            handle_error(ui, &error, true).await;
        }
    }
    ui.interaction.borrow_mut().busy = false;
}

pub fn history_action(ui: &Ui, undo: bool) {
    let ui = ui.clone();
    leptos::task::spawn_local(async move {
        close_text_editor(&ui, false);
        let previous_file = current_file(&ui);
        ui.interaction.borrow_mut().busy = true;
        ui.set_status(if undo { "Undoing..." } else { "Redoing..." }, false);
        let result = if undo {
            api::undo().await
        } else {
            api::redo().await
        };
        match result {
            Ok(result) => {
                finish_response(&ui, result, ActionOpts::keep_selection(), previous_file).await;
            }
            Err(error) => handle_error(&ui, &error, true).await,
        }
        ui.interaction.borrow_mut().busy = false;
    });
}

pub fn reload_from_disk(ui: &Ui) {
    let ui = ui.clone();
    leptos::task::spawn_local(async move {
        reload_now(&ui, false).await;
    });
}

async fn reload_now(ui: &Ui, silent: bool) {
    close_text_editor(ui, false);
    let previous_file = current_file(ui);
    ui.interaction.borrow_mut().busy = true;
    if !silent {
        ui.set_status("Reloading...", false);
    }
    match api::reload().await {
        Ok(result) => {
            finish_reload(ui, result, previous_file).await;
            if silent {
                ui.toast("Reloaded changes from disk", false);
            }
        }
        Err(error) => handle_error(ui, &error, false).await,
    }
    ui.interaction.borrow_mut().busy = false;
}

async fn finish_response(
    ui: &Ui,
    result: ActionResponse,
    opts: ActionOpts,
    previous_file: Option<String>,
) {
    let project = result.project.clone();
    let current = resolve_current(ui, &result, &project, previous_file, opts.keep_slide);
    ui.project.set(Some(project));
    let selection = if !result.selection.is_empty() {
        result.selection.clone()
    } else if opts.keep_selection {
        ui.selection.get_untracked()
    } else {
        Vec::new()
    };
    match load_slide(ui, current, Some(selection)).await {
        Ok(()) => ui.set_status("Saved", false),
        Err(error) => handle_error(ui, &error, false).await,
    }
}

async fn finish_reload(ui: &Ui, result: ActionResponse, previous_file: Option<String>) {
    let project = result.project.clone();
    let current = resolve_current(ui, &result, &project, previous_file, true);
    ui.project.set(Some(project));
    if let Err(error) = load_slide(ui, current, Some(Vec::new())).await {
        handle_error(ui, &error, false).await;
        return;
    }
    ui.set_status("Saved", false);
}

fn resolve_current(
    ui: &Ui,
    result: &ActionResponse,
    project: &ProjectInfo,
    previous_file: Option<String>,
    keep_slide: bool,
) -> usize {
    let max = project.slides.len().saturating_sub(1);
    if !keep_slide && let Some(slide) = result.slide {
        return slide.min(max);
    }
    if let Some(file) = previous_file
        && let Some(found) = project.slides.iter().position(|slide| slide.file == file)
    {
        return found;
    }
    ui.current.get_untracked().min(max)
}

fn current_file(ui: &Ui) -> Option<String> {
    let current = ui.current.get_untracked();
    ui.project
        .get_untracked()
        .and_then(|project| project.slides.get(current).map(|slide| slide.file.clone()))
}

async fn handle_error(ui: &Ui, error: &api::ApiError, try_reload: bool) {
    ui.set_status("Error", true);
    ui.toast(error.message.clone(), true);
    if !try_reload {
        return;
    }
    if error.status == 409 && error.message.contains("changed on disk") {
        Box::pin(reload_now(ui, true)).await;
        return;
    }
    if let Err(reload_error) = load_project(ui).await {
        ui.toast(reload_error.message, true);
        return;
    }
    let current = ui.current.get_untracked();
    if let Err(reload_error) = load_slide(ui, current, None).await {
        ui.toast(reload_error.message, true);
    }
}

pub fn boot(ui: &Ui) {
    let ui = ui.clone();
    leptos::task::spawn_local(async move {
        if let Err(error) = load_project(&ui).await {
            ui.set_status("Error", true);
            ui.toast(error.message, true);
            return;
        }
        let project_empty = ui
            .project
            .get_untracked()
            .map(|project| project.slides.is_empty())
            .unwrap_or(true);
        if project_empty {
            ui.toast("This deck has no slides.", false);
            return;
        }
        if let Err(error) = load_slide(&ui, ui.current.get_untracked(), Some(Vec::new())).await {
            ui.set_status("Error", true);
            ui.toast(error.message, true);
            return;
        }
        ui.set_status("Saved", false);
        let center_ui = ui.clone();
        leptos::task::spawn_local(async move {
            TimeoutFuture::new(0).await;
            crate::stage::relayout(&center_ui);
            crate::stage::center_stage_scroll(&center_ui);
        });
        poll_loop(ui.clone());
    });
}

fn poll_loop(ui: Ui) {
    leptos::task::spawn_local(async move {
        loop {
            TimeoutFuture::new(1500).await;
            poll_once(&ui).await;
        }
    });
}

async fn poll_once(ui: &Ui) {
    let hidden = web_sys::window()
        .and_then(|window| window.document())
        .map(|document| document.hidden())
        .unwrap_or(false);
    if hidden || ui.project.get_untracked().is_none() {
        return;
    }
    {
        let interaction = ui.interaction.borrow();
        if interaction.poll_busy
            || interaction.busy
            || interaction.auto_reload_busy
            || interaction.is_active()
            || now() < interaction.reload_blocked_until
        {
            return;
        }
    }
    if ui.text_edit.get_untracked().is_some()
        || ui.presentation.get_untracked().is_some()
        || document_is_editing()
    {
        return;
    }
    ui.interaction.borrow_mut().poll_busy = true;
    let result = api::status().await;
    ui.interaction.borrow_mut().poll_busy = false;
    match result {
        Ok(status) if status.changed => auto_reload(ui).await,
        _ => {}
    }
}

async fn auto_reload(ui: &Ui) {
    if ui.interaction.borrow().auto_reload_busy {
        return;
    }
    ui.interaction.borrow_mut().auto_reload_busy = true;
    let previous_file = current_file(ui);
    match api::reload().await {
        Ok(result) => {
            let project = result.project.clone();
            let current = resolve_current(ui, &result, &project, previous_file, true);
            ui.project.set(Some(project));
            ui.selection.set(Vec::new());
            match load_slide(ui, current, Some(Vec::new())).await {
                Ok(()) => {
                    ui.set_status("Saved", false);
                    ui.toast("Reloaded changes from disk", false);
                }
                Err(error) => handle_error(ui, &error, false).await,
            }
        }
        Err(error) => {
            ui.interaction.borrow_mut().reload_blocked_until = now() + 3000.0;
            ui.set_status("Reload failed", true);
            ui.toast(
                format!(
                    "Project changed on disk but could not be loaded: {}",
                    error.message
                ),
                true,
            );
        }
    }
    ui.interaction.borrow_mut().auto_reload_busy = false;
}

pub fn element_by_id<T: JsCast>(id: &str) -> Option<T> {
    web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.get_element_by_id(id))
        .and_then(|element| element.dyn_into::<T>().ok())
}

pub fn input_value(event: &web_sys::Event) -> String {
    let Some(target) = event.target() else {
        return String::new();
    };
    if let Ok(input) = target.clone().dyn_into::<HtmlInputElement>() {
        return input.value();
    }
    if let Ok(select) = target.clone().dyn_into::<HtmlSelectElement>() {
        return select.value();
    }
    target
        .dyn_into::<HtmlTextAreaElement>()
        .map(|textarea| textarea.value())
        .unwrap_or_default()
}

pub fn textarea_value(event: &web_sys::Event) -> String {
    event
        .target()
        .and_then(|target| target.dyn_into::<HtmlTextAreaElement>().ok())
        .map(|textarea| textarea.value())
        .unwrap_or_default()
}
