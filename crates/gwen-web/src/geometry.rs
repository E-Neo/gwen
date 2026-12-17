//! Pure geometry helpers shared by the canvas stage and inspector.

use gwen_editor_core::{ShapeView, SlideView};
use serde_json::Value as Json;

pub fn clamp(value: f64, min: f64, max: f64) -> f64 {
    value.min(max).max(min)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    pub fn right(self) -> f64 {
        self.x + self.w
    }

    pub fn bottom(self) -> f64 {
        self.y + self.h
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuideAxis {
    Vertical,
    Horizontal,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Guide {
    pub axis: GuideAxis,
    pub value: f64,
}

pub fn selection_bounds(shapes: &[&ShapeView]) -> Option<Rect> {
    let first = *shapes.first()?;
    let mut rect = Rect {
        x: first.x,
        y: first.y,
        w: first.w,
        h: first.h,
    };
    for shape in &shapes[1..] {
        let left = rect.x.min(shape.x);
        let top = rect.y.min(shape.y);
        let right = rect.right().max(shape.x + shape.w);
        let bottom = rect.bottom().max(shape.y + shape.h);
        rect = Rect {
            x: left,
            y: top,
            w: right - left,
            h: bottom - top,
        };
    }
    Some(rect)
}

pub fn snap_targets_x(slide: &SlideView, selection: &[usize]) -> Vec<f64> {
    axis_targets(slide, selection, true)
}

pub fn snap_targets_y(slide: &SlideView, selection: &[usize]) -> Vec<f64> {
    axis_targets(slide, selection, false)
}

fn axis_targets(slide: &SlideView, selection: &[usize], horizontal: bool) -> Vec<f64> {
    let (start, end) = if horizontal {
        (0.0, slide.width)
    } else {
        (0.0, slide.height)
    };
    let mut values = vec![start, end, end / 2.0];
    for shape in &slide.shapes {
        if selection.contains(&shape.index) {
            continue;
        }
        if horizontal {
            values.extend([shape.x, shape.x + shape.w, shape.x + shape.w / 2.0]);
        } else {
            values.extend([shape.y, shape.y + shape.h, shape.y + shape.h / 2.0]);
        }
    }
    values
}

fn nearest(value: f64, targets: &[f64], threshold: f64) -> Option<f64> {
    let mut best: Option<(f64, f64)> = None;
    for &target in targets {
        let distance = (target - value).abs();
        if distance <= threshold && best.is_none_or(|(_, current)| distance < current) {
            best = Some((target, distance));
        }
    }
    best.map(|(target, _)| target)
}

pub fn snap_move(
    bounds: Rect,
    dx: f64,
    dy: f64,
    x_targets: &[f64],
    y_targets: &[f64],
    threshold: f64,
) -> (f64, f64, Vec<Guide>) {
    let mut dx = dx;
    let mut dy = dy;
    let mut guides = Vec::new();
    for value in [
        bounds.x + dx,
        bounds.x + bounds.w / 2.0 + dx,
        bounds.right() + dx,
    ] {
        if let Some(target) = nearest(value, x_targets, threshold) {
            dx += target - value;
            guides.push(Guide {
                axis: GuideAxis::Vertical,
                value: target,
            });
            break;
        }
    }
    for value in [
        bounds.y + dy,
        bounds.y + bounds.h / 2.0 + dy,
        bounds.bottom() + dy,
    ] {
        if let Some(target) = nearest(value, y_targets, threshold) {
            dy += target - value;
            guides.push(Guide {
                axis: GuideAxis::Horizontal,
                value: target,
            });
            break;
        }
    }
    (dx, dy, guides)
}

pub fn snap_resize(
    mut rect: Rect,
    handle: &str,
    x_targets: &[f64],
    y_targets: &[f64],
    threshold: f64,
) -> (Rect, Vec<Guide>) {
    let mut guides = Vec::new();
    if handle.contains('w')
        && let Some(target) = nearest(rect.x, x_targets, threshold)
    {
        let right = rect.right();
        rect.x = target;
        rect.w = right - rect.x;
        guides.push(Guide {
            axis: GuideAxis::Vertical,
            value: target,
        });
    }
    if handle.contains('e') {
        let right = rect.right();
        if let Some(target) = nearest(right, x_targets, threshold) {
            rect.w = target - rect.x;
            guides.push(Guide {
                axis: GuideAxis::Vertical,
                value: target,
            });
        }
    }
    if handle.contains('n')
        && let Some(target) = nearest(rect.y, y_targets, threshold)
    {
        let bottom = rect.bottom();
        rect.y = target;
        rect.h = bottom - rect.y;
        guides.push(Guide {
            axis: GuideAxis::Horizontal,
            value: target,
        });
    }
    if handle.contains('s') {
        let bottom = rect.bottom();
        if let Some(target) = nearest(bottom, y_targets, threshold) {
            rect.h = target - rect.y;
            guides.push(Guide {
                axis: GuideAxis::Horizontal,
                value: target,
            });
        }
    }
    (rect, guides)
}

pub fn resize_rect(original: Rect, dx: f64, dy: f64, handle: &str) -> Rect {
    let mut x = original.x;
    let mut y = original.y;
    let mut w = original.w;
    let mut h = original.h;
    let right = original.right();
    let bottom = original.bottom();
    if handle.contains('w') {
        x = (original.x + dx).min(right - 0.1);
        w = right - x;
    }
    if handle.contains('e') {
        w = (original.w + dx).max(0.1);
    }
    if handle.contains('n') {
        y = (original.y + dy).min(bottom - 0.1);
        h = bottom - y;
    }
    if handle.contains('s') {
        h = (original.h + dy).max(0.1);
    }
    Rect { x, y, w, h }
}

pub fn marquee_hits(shapes: &[ShapeView], start: (f64, f64), end: (f64, f64)) -> Vec<usize> {
    let x1 = start.0.min(end.0);
    let x2 = start.0.max(end.0);
    let y1 = start.1.min(end.1);
    let y2 = start.1.max(end.1);
    if x2 - x1 < 0.02 && y2 - y1 < 0.02 {
        return Vec::new();
    }
    let eps = 1e-6;
    shapes
        .iter()
        .filter(|shape| {
            shape.x >= x1 - eps
                && shape.y >= y1 - eps
                && shape.x + shape.w <= x2 + eps
                && shape.y + shape.h <= y2 + eps
        })
        .map(|shape| shape.index)
        .collect()
}

pub fn format_inches(value: f64) -> String {
    if !value.is_finite() {
        return String::new();
    }
    let rounded = (value * 10_000.0).round() / 10_000.0;
    format!("{rounded}in")
}

pub fn color_value(value: Option<&Json>) -> String {
    match value {
        Some(Json::String(text)) => text.clone(),
        Some(Json::Object(map)) => map
            .get("color")
            .and_then(Json::as_str)
            .unwrap_or_default()
            .to_string(),
        _ => String::new(),
    }
}

pub fn normalize_hex(value: &str) -> Option<String> {
    let raw = value.trim();
    let hex = raw.strip_prefix('#').unwrap_or(raw);
    if hex.len() == 6 && hex.chars().all(|c| c.is_ascii_hexdigit()) {
        Some(format!("#{hex}"))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
        Rect { x, y, w, h }
    }

    #[test]
    fn snapping_matches_edges_and_centers() {
        let (dx, dy, guides) = snap_move(rect(1.0, 1.0, 2.0, 1.0), 0.03, 0.04, &[3.0], &[2.0], 0.1);
        assert!((dx - 0.0).abs() < 1e-9);
        assert!((dy - 0.0).abs() < 1e-9);
        assert_eq!(guides.len(), 2);
    }

    #[test]
    fn resize_keeps_minimum_size_and_snaps() {
        let resized = resize_rect(rect(1.0, 1.0, 2.0, 1.0), 5.0, 0.0, "w");
        assert!((resized.x - 2.9).abs() < 1e-9);
        assert!((resized.w - 0.1).abs() < 1e-9);
        let (snapped, guides) = snap_resize(rect(1.0, 1.0, 2.0, 1.0), "e", &[3.02], &[], 0.1);
        assert!((snapped.w - 2.02).abs() < 1e-9);
        assert_eq!(guides.len(), 1);
    }

    #[test]
    fn marquee_selects_fully_enclosed_shapes() {
        let shapes = vec![
            ShapeView {
                index: 0,
                kind: "text".into(),
                ty: "text".into(),
                x: 1.0,
                y: 1.0,
                w: 1.0,
                h: 1.0,
                x_raw: None,
                y_raw: None,
                w_raw: None,
                h_raw: None,
                rotate: 0.0,
                flip_h: false,
                flip_v: false,
                placeholder: None,
                move_locked: false,
                resize_locked: false,
                text: None,
                paragraphs: Vec::new(),
                effective: Json::Null,
                image_src: None,
            },
            ShapeView {
                index: 1,
                kind: "text".into(),
                ty: "text".into(),
                x: 2.5,
                y: 1.0,
                w: 1.0,
                h: 1.0,
                x_raw: None,
                y_raw: None,
                w_raw: None,
                h_raw: None,
                rotate: 0.0,
                flip_h: false,
                flip_v: false,
                placeholder: None,
                move_locked: false,
                resize_locked: false,
                text: None,
                paragraphs: Vec::new(),
                effective: Json::Null,
                image_src: None,
            },
        ];
        assert_eq!(marquee_hits(&shapes, (0.5, 0.5), (4.0, 2.5)), vec![0, 1]);
        assert_eq!(marquee_hits(&shapes, (0.5, 0.5), (3.0, 2.5)), vec![0]);
    }

    #[test]
    fn color_normalization_accepts_hash_or_bare_hex() {
        assert_eq!(normalize_hex("#aabbcc").as_deref(), Some("#aabbcc"));
        assert_eq!(normalize_hex("aabbcc").as_deref(), Some("#aabbcc"));
        assert_eq!(normalize_hex("red"), None);
    }
}
