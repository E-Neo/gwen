//! Thin async client for the local editor API.

use gloo_net::http::Request;
use gwen_editor_core::{
    Action, ActionResponse, PresentResponse, ProjectInfo, SlideResponse, StatusResponse,
};
use serde::de::DeserializeOwned;
use serde_json::Value;

#[derive(Debug, Clone)]
pub struct ApiError {
    pub status: u16,
    pub message: String,
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

async fn decode<T: DeserializeOwned>(response: gloo_net::http::Response) -> Result<T, ApiError> {
    let status = response.status();
    if !response.ok() {
        let message = response
            .text()
            .await
            .ok()
            .and_then(|text| serde_json::from_str::<Value>(&text).ok())
            .and_then(|value| {
                value
                    .get("error")
                    .and_then(Value::as_str)
                    .map(str::to_string)
            })
            .unwrap_or_else(|| response.status_text().to_string());
        return Err(ApiError { status, message });
    }
    response.json::<T>().await.map_err(|err| ApiError {
        status,
        message: format!("Could not read the server response: {err}"),
    })
}

async fn call<T: DeserializeOwned>(
    request: Result<Request, gloo_net::Error>,
) -> Result<T, ApiError> {
    let request = request.map_err(|err| ApiError {
        status: 0,
        message: format!("Could not create the request: {err}"),
    })?;
    let response = request.send().await.map_err(|err| ApiError {
        status: 0,
        message: format!("Could not reach the editor server: {err}"),
    })?;
    decode(response).await
}

pub async fn project() -> Result<ProjectInfo, ApiError> {
    call(Request::get("/api/project").build()).await
}

pub async fn slide(index: usize) -> Result<SlideResponse, ApiError> {
    call(Request::get(&format!("/api/slide/{index}")).build()).await
}

pub async fn status() -> Result<StatusResponse, ApiError> {
    call(Request::get("/api/status").build()).await
}

pub async fn present() -> Result<PresentResponse, ApiError> {
    call(Request::get("/api/present").build()).await
}

pub async fn action(action: &Action) -> Result<ActionResponse, ApiError> {
    let body = serde_json::to_string(action).map_err(|err| ApiError {
        status: 0,
        message: format!("Could not encode the action: {err}"),
    })?;
    call(
        Request::post("/api/action")
            .header("Content-Type", "application/json")
            .body(body),
    )
    .await
}

pub async fn undo() -> Result<ActionResponse, ApiError> {
    call(Request::post("/api/undo").build()).await
}

pub async fn redo() -> Result<ActionResponse, ApiError> {
    call(Request::post("/api/redo").build()).await
}

pub async fn reload() -> Result<ActionResponse, ApiError> {
    call(Request::post("/api/reload").build()).await
}
