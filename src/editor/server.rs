//! Axum-based localhost server for the Leptos/WASM editor.

use std::path::Path;
use std::sync::{Arc, Mutex};

use axum::body::Body;
use axum::extract::{DefaultBodyLimit, Path as AxumPath, State};
use axum::http::{HeaderValue, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use miette::{Result, miette};
use serde_json::{Value, json};

use super::{Action, Editor};

const MAX_BODY: usize = 32 * 1024 * 1024;

const INDEX_HTML: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/web/index.html"));
const STYLE_CSS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/web/style.css"));
const GWEN_WEB_JS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/web/gwen_web.js"));
const GWEN_WEB_WASM: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/web/gwen_web_bg.wasm"));

type SharedEditor = Arc<Mutex<Editor>>;

struct ApiError {
    status: StatusCode,
    message: String,
}

impl ApiError {
    fn new(status: StatusCode, message: impl Into<String>) -> Self {
        Self {
            status,
            message: message.into(),
        }
    }
}

impl From<miette::Report> for ApiError {
    fn from(err: miette::Report) -> Self {
        Self::new(StatusCode::CONFLICT, format!("{err:?}"))
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.status, Json(json!({ "error": self.message }))).into_response()
    }
}

async fn with_editor<T, F>(state: &SharedEditor, f: F) -> Result<T, ApiError>
where
    T: Send + 'static,
    F: FnOnce(&mut Editor) -> miette::Result<T> + Send + 'static,
{
    let state = Arc::clone(state);
    tokio::task::spawn_blocking(move || {
        let mut editor = state.lock().map_err(|_| miette!("editor lock poisoned"))?;
        f(&mut editor)
    })
    .await
    .map_err(|err| {
        ApiError::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            format!("editor task failed: {err}"),
        )
    })?
    .map_err(ApiError::from)
}

async fn project(State(state): State<SharedEditor>) -> Result<Json<Value>, ApiError> {
    let value = with_editor(&state, |editor| Ok(editor.project_json())).await?;
    Ok(Json(value))
}

async fn status(State(state): State<SharedEditor>) -> Result<Json<Value>, ApiError> {
    let value = with_editor(&state, |editor| editor.disk_status()).await?;
    Ok(Json(value))
}

async fn present(State(state): State<SharedEditor>) -> Result<Json<Value>, ApiError> {
    let value = with_editor(&state, |editor| Ok(editor.present_json())).await?;
    Ok(Json(value))
}

async fn action(
    State(state): State<SharedEditor>,
    Json(action): Json<Action>,
) -> Result<Json<Value>, ApiError> {
    let value = with_editor(&state, move |editor| editor.apply(&action)).await?;
    Ok(Json(value))
}

async fn undo(State(state): State<SharedEditor>) -> Result<Json<Value>, ApiError> {
    let value = with_editor(&state, |editor| editor.undo()).await?;
    Ok(Json(value))
}

async fn redo(State(state): State<SharedEditor>) -> Result<Json<Value>, ApiError> {
    let value = with_editor(&state, |editor| editor.redo()).await?;
    Ok(Json(value))
}

async fn reload(State(state): State<SharedEditor>) -> Result<Json<Value>, ApiError> {
    let value = with_editor(&state, |editor| {
        editor.reload_external().map(|project| {
            json!({
                "revision": project.get("revision").cloned().unwrap_or(json!(0)),
                "slide": null,
                "selection": [],
                "section": null,
                "project": project,
            })
        })
    })
    .await?;
    Ok(Json(value))
}

async fn slide_route(
    State(state): State<SharedEditor>,
    AxumPath(rest): AxumPath<String>,
) -> Response {
    if let Some(index_text) = rest.strip_suffix(".svg") {
        let index = match index_text.parse::<usize>() {
            Ok(index) => index,
            Err(_) => {
                return ApiError::new(StatusCode::BAD_REQUEST, "invalid slide index")
                    .into_response();
            }
        };
        return match with_editor(&state, move |editor| editor.svg(index).map(String::from)).await {
            Ok(svg) => Response::builder()
                .status(StatusCode::OK)
                .header(header::CONTENT_TYPE, "image/svg+xml")
                .header(header::CACHE_CONTROL, "no-store")
                .body(Body::from(svg))
                .unwrap(),
            Err(err) => ApiError::new(StatusCode::NOT_FOUND, err.message).into_response(),
        };
    }
    let index = match rest.parse::<usize>() {
        Ok(index) => index,
        Err(_) => {
            return ApiError::new(StatusCode::BAD_REQUEST, "invalid slide index").into_response();
        }
    };
    match with_editor(&state, move |editor| editor.slide_json(index)).await {
        Ok(value) => Json(value).into_response(),
        Err(err) => err.into_response(),
    }
}

fn asset_content(path: &str) -> Option<(&'static [u8], &'static str)> {
    match path {
        "index.html" => Some((INDEX_HTML, "text/html; charset=utf-8")),
        "style.css" => Some((STYLE_CSS, "text/css; charset=utf-8")),
        "gwen_web.js" => Some((GWEN_WEB_JS, "text/javascript; charset=utf-8")),
        "gwen_web_bg.wasm" => Some((GWEN_WEB_WASM, "application/wasm")),
        _ => None,
    }
}

fn asset_response(path: &str) -> Response {
    let Some((bytes, mime)) = asset_content(path) else {
        return (StatusCode::NOT_FOUND, "not found").into_response();
    };
    let mut response = Response::new(Body::from(bytes));
    if let Ok(value) = HeaderValue::from_str(mime) {
        response.headers_mut().insert(header::CONTENT_TYPE, value);
    }
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

async fn fallback(uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    if path.starts_with("api/") {
        return ApiError::new(StatusCode::NOT_FOUND, "not found").into_response();
    }
    let path = if path.is_empty() { "index.html" } else { path };
    asset_response(path)
}

fn app(editor: SharedEditor) -> Router {
    Router::new()
        .route("/api/project", get(project))
        .route("/api/status", get(status))
        .route("/api/present", get(present))
        .route("/api/slide/{*rest}", get(slide_route))
        .route("/api/action", post(action))
        .route("/api/undo", post(undo))
        .route("/api/redo", post(redo))
        .route("/api/reload", post(reload))
        .fallback(fallback)
        .layer(DefaultBodyLimit::max(MAX_BODY))
        .with_state(editor)
}

fn open_browser(url: &str) {
    #[cfg(target_os = "linux")]
    let command = std::process::Command::new("xdg-open").arg(url).spawn();
    #[cfg(target_os = "macos")]
    let command = std::process::Command::new("open").arg(url).spawn();
    #[cfg(target_os = "windows")]
    let command = std::process::Command::new("cmd")
        .args(["/C", "start", "", url])
        .spawn();
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
    let command: std::io::Result<std::process::Child> = Err(std::io::Error::other("unsupported"));
    let _ = command;
}

/// Start the new editor server. `port` 0 asks the OS for a free port.
pub fn serve(dir: &Path, port: u16, no_open: bool) -> Result<()> {
    if !dir.join("main.toml").is_file() {
        return Err(miette!(
            "`{}` is not a gwen project (no main.toml)",
            dir.display()
        ));
    }
    let editor = Arc::new(Mutex::new(Editor::open(dir)?));
    let app = app(editor);
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|err| miette!("cannot start the async runtime: {err}"))?;
    runtime.block_on(async move {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", port))
            .await
            .map_err(|err| miette!("cannot listen on 127.0.0.1:{port}: {err}"))?;
        let addr = listener
            .local_addr()
            .map_err(|err| miette!("cannot read the server address: {err}"))?;
        let url = format!("http://127.0.0.1:{}/", addr.port());
        eprintln!("gwen edit: {url}");
        eprintln!("press Ctrl+C to stop");
        if !no_open {
            open_browser(&url);
        }
        axum::serve(listener, app)
            .with_graceful_shutdown(async {
                let _ = tokio::signal::ctrl_c().await;
            })
            .await
            .map_err(|err| miette!("server error: {err}"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::Request;
    use std::sync::atomic::{AtomicU32, Ordering};
    use tower::ServiceExt;

    fn project() -> std::path::PathBuf {
        static N: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "gwen-edit-axum-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("slides")).unwrap();
        std::fs::create_dir_all(dir.join("masters")).unwrap();
        std::fs::write(
            dir.join("main.toml"),
            "[presentation]\ntitle = \"server\"\nwidth = \"10in\"\nheight = \"7.5in\"\n\n[theme]\nmajor_font = \"Arial\"\nminor_font = \"Arial\"\n\n[[sections]]\ntitle = \"S\"\nslides = [\"a.toml\"]\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("masters").join("base.toml"),
            "background = { color = \"FFFFFF\" }\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("slides").join("a.toml"),
            "master = \"base\"\n\n[[shapes]]\ntype = \"text\"\nx = \"1in\"\ny = \"1in\"\nw = \"2in\"\nh = \"1in\"\ntext = \"hi\"\n",
        )
        .unwrap();
        dir
    }

    async fn body_text(response: Response) -> String {
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        String::from_utf8(bytes.to_vec()).unwrap()
    }

    #[tokio::test]
    async fn serves_embedded_assets_and_api() {
        let dir = project();
        let editor = Arc::new(Mutex::new(Editor::open(&dir).unwrap()));
        let app = app(editor);

        let response = app
            .clone()
            .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let html = body_text(response).await;
        assert!(html.contains("gwen_web.js"), "{html}");

        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/gwen_web_bg.wasm")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(
            response
                .headers()
                .get(header::CONTENT_TYPE)
                .unwrap()
                .to_str()
                .unwrap(),
            "application/wasm"
        );

        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/project")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let project = body_text(response).await;
        assert!(project.contains("\"slides\""), "{project}");

        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/action")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(
                        r#"{"type":"move","slide":0,"indices":[0],"dx":0.1,"dy":0.1}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let action = body_text(response).await;
        assert!(action.contains("\"selection\":[0]"), "{action}");

        let response = app
            .oneshot(
                Request::builder()
                    .uri("/api/nope")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }
}
