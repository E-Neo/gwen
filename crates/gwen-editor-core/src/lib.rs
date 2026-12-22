//! Shared JSON types for the gwen editor API.
//!
//! The legacy server, the Axum server, and the Leptos client all use these
//! definitions so the wire contract cannot drift.

use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value as Json;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Action {
    Move {
        slide: usize,
        indices: Vec<usize>,
        dx: f64,
        dy: f64,
    },
    Resize {
        slide: usize,
        index: usize,
        x: f64,
        y: f64,
        w: f64,
        h: f64,
    },
    SetShape {
        slide: usize,
        index: usize,
        keys: BTreeMap<String, Json>,
    },
    SetGeometry {
        slide: usize,
        index: usize,
        /// `x`, `y`, `w` or `h`.
        key: String,
        /// A length with its unit (`1.25in`, `2cm`, `25mm`, `72pt`, `50%`) or
        /// a bare EMU integer. The unit is written back as requested.
        value: String,
    },
    SetParagraph {
        slide: usize,
        index: usize,
        paragraph: usize,
        text: String,
    },
    SetSlide {
        slide: usize,
        /// `None` means keep the current background, `Some(None)` clears it,
        /// and `Some(Some(value))` sets a color string or background table.
        #[serde(
            default,
            skip_serializing_if = "Option::is_none",
            deserialize_with = "double_option"
        )]
        background: Option<Option<Json>>,
        /// `None` means keep the current notes; an empty string clears them.
        #[serde(default)]
        notes: Option<String>,
    },
    AddText {
        slide: usize,
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        #[serde(default)]
        text: Option<String>,
    },
    AddShape {
        slide: usize,
        shape_type: String,
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        #[serde(default)]
        text: Option<String>,
    },
    AddImage {
        slide: usize,
        /// Original file name; its extension chooses the media type.
        name: String,
        /// Base64 payload, with or without a `data:` prefix.
        data: String,
        #[serde(default)]
        x: Option<f64>,
        #[serde(default)]
        y: Option<f64>,
        #[serde(default)]
        w: Option<f64>,
        #[serde(default)]
        h: Option<f64>,
    },
    ReplaceImage {
        slide: usize,
        index: usize,
        name: String,
        data: String,
    },
    Align {
        slide: usize,
        indices: Vec<usize>,
        /// `left`, `center`, `right`, `top`, `middle` or `bottom`.
        edge: String,
    },
    Distribute {
        slide: usize,
        indices: Vec<usize>,
        /// `horizontal` or `vertical`.
        axis: String,
    },
    DeleteShapes {
        slide: usize,
        indices: Vec<usize>,
    },
    DuplicateShapes {
        slide: usize,
        indices: Vec<usize>,
    },
    ZOrder {
        slide: usize,
        indices: Vec<usize>,
        op: String,
    },
    AddSlide {
        #[serde(default)]
        after: Option<usize>,
        #[serde(default)]
        section: Option<usize>,
    },
    DeleteSlide {
        slide: usize,
    },
    DuplicateSlide {
        slide: usize,
    },
    MoveSlide {
        from: usize,
        to: usize,
        #[serde(default)]
        section: Option<usize>,
    },
    MoveSection {
        from: usize,
        to: usize,
    },
    AddSection {
        #[serde(default)]
        after: Option<usize>,
        #[serde(default)]
        title: Option<String>,
    },
    RenameSection {
        section: usize,
        title: String,
    },
    DeleteSection {
        section: usize,
    },
}

fn double_option<'de, D>(deserializer: D) -> std::result::Result<Option<Option<Json>>, D::Error>
where
    D: Deserializer<'de>,
{
    Option::<Json>::deserialize(deserializer).map(Some)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeckView {
    pub title: String,
    pub width: f64,
    pub height: f64,
    pub sections: Vec<SectionView>,
    pub slides: Vec<SlideView>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SectionView {
    pub title: String,
    pub slides: Vec<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SlideView {
    pub index: usize,
    pub file: String,
    pub stem: String,
    pub section: usize,
    pub width: f64,
    pub height: f64,
    pub svg: String,
    pub background: Json,
    pub notes: Option<String>,
    pub shapes: Vec<ShapeView>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShapeView {
    pub index: usize,
    pub kind: String,
    #[serde(rename = "type")]
    pub ty: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub x_raw: Option<String>,
    pub y_raw: Option<String>,
    pub w_raw: Option<String>,
    pub h_raw: Option<String>,
    pub rotate: f64,
    pub flip_h: bool,
    pub flip_v: bool,
    pub placeholder: Option<String>,
    pub move_locked: bool,
    pub resize_locked: bool,
    pub text: Option<String>,
    pub paragraphs: Vec<ParagraphView>,
    pub effective: Json,
    pub image_src: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParagraphView {
    pub text: String,
    pub options: Json,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SlideMeta {
    pub index: usize,
    pub file: String,
    pub stem: String,
    pub section: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectInfo {
    pub revision: u64,
    pub title: String,
    pub width: f64,
    pub height: f64,
    pub sections: Vec<SectionView>,
    pub slides: Vec<SlideMeta>,
    #[serde(rename = "canUndo")]
    pub can_undo: bool,
    #[serde(rename = "canRedo")]
    pub can_redo: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SlideResponse {
    pub revision: u64,
    pub slide: SlideView,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActionResponse {
    pub revision: u64,
    pub slide: Option<usize>,
    pub section: Option<usize>,
    pub selection: Vec<usize>,
    pub project: ProjectInfo,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StatusResponse {
    pub revision: u64,
    pub changed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PresentResponse {
    pub title: String,
    pub width: f64,
    pub height: f64,
    pub slides: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn set_slide_omits_untouched_background() {
        let action = Action::SetSlide {
            slide: 2,
            background: None,
            notes: Some("speaker notes".into()),
        };
        let value = serde_json::to_value(&action).unwrap();
        assert!(value.get("background").is_none(), "{value}");
        assert_eq!(value["notes"], "speaker notes");

        let parsed: Action = serde_json::from_value(json!({
            "type": "set_slide",
            "slide": 2,
            "notes": "speaker notes"
        }))
        .unwrap();
        match parsed {
            Action::SetSlide { background, .. } => assert!(background.is_none()),
            _ => panic!("expected set_slide"),
        }
    }

    #[test]
    fn set_slide_distinguishes_clear_from_value() {
        let clear = Action::SetSlide {
            slide: 0,
            background: Some(None),
            notes: None,
        };
        let clear_value = serde_json::to_value(&clear).unwrap();
        assert!(clear_value.get("background").is_some());
        assert!(clear_value["background"].is_null());
        let parsed: Action = serde_json::from_value(clear_value).unwrap();
        match parsed {
            Action::SetSlide { background, .. } => {
                assert!(matches!(background, Some(None)));
            }
            _ => panic!("expected set_slide"),
        }

        let color = Action::SetSlide {
            slide: 0,
            background: Some(Some(json!("EEF2FF"))),
            notes: None,
        };
        let color_value = serde_json::to_value(&color).unwrap();
        assert_eq!(color_value["background"], "EEF2FF");
        let parsed: Action = serde_json::from_value(color_value).unwrap();
        match parsed {
            Action::SetSlide { background, .. } => {
                assert!(
                    matches!(background, Some(Some(Json::String(ref value))) if value == "EEF2FF")
                );
            }
            _ => panic!("expected set_slide"),
        }
    }
}
