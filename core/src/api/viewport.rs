//! Viewport management API endpoints

use axum::{
    extract::{Path, State},
    http::header,
    response::IntoResponse,
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::viewport::{Camera3D, MprPlane, TransferFunctionNode};
use crate::{AppState, Result};

/// Request to create a viewport
#[derive(Debug, Deserialize)]
pub struct CreateViewportRequest {
    /// Optional purpose/label for the viewport
    pub purpose: Option<String>,
}

/// Response from viewport creation
#[derive(Debug, Serialize)]
pub struct CreateViewportResponse {
    pub viewport_id: Uuid,
}

/// Request to bind a series to a viewport
#[derive(Debug, Deserialize)]
pub struct BindSeriesRequest {
    /// Study ID containing the series
    pub study_id: Uuid,
    /// Series instance UID to bind
    pub series_uid: String,
}

/// Request to set slice index
#[derive(Debug, Deserialize)]
pub struct SetSliceRequest {
    pub index: u32,
}

/// Request to set window/level
#[derive(Debug, Deserialize)]
pub struct SetWindowLevelRequest {
    pub center: f64,
    pub width: f64,
}

/// Viewport state response
#[derive(Debug, Serialize)]
pub struct ViewportStateResponse {
    pub id: Uuid,
    pub purpose: Option<String>,
    pub bound_series: Option<BoundSeriesInfo>,
    pub slice_index: u32,
    pub slice_count: u32,
    pub window_center: f64,
    pub window_width: f64,
    pub image_width: u32,
    pub image_height: u32,
}

#[derive(Debug, Serialize)]
pub struct BoundSeriesInfo {
    pub study_id: Uuid,
    pub series_uid: String,
}

/// Simple success response
#[derive(Debug, Serialize)]
pub struct SuccessResponse {
    pub status: String,
}

/// Request to set MPR slice
#[derive(Debug, Deserialize)]
pub struct SetMprSliceRequest {
    pub plane: String,  // "axial", "sagittal", "coronal"
    pub slice_index: u32,
}

/// Request to render MPR
#[derive(Debug, Deserialize)]
pub struct RenderMprRequest {
    pub plane: String,
    #[serde(default)]
    pub slice_index: Option<u32>,
}

/// Request to render 3D with camera
#[derive(Debug, Deserialize)]
pub struct Render3DRequest {
    pub camera: Option<CameraRequest>,
    #[serde(default = "default_render_width")]
    pub width: u32,
    #[serde(default = "default_render_height")]
    pub height: u32,
}

fn default_render_width() -> u32 { 512 }
fn default_render_height() -> u32 { 512 }

#[derive(Debug, Deserialize)]
pub struct CameraRequest {
    pub yaw: f64,
    pub pitch: f64,
    pub distance: f64,
}

/// Request to set transfer function
#[derive(Debug, Deserialize)]
pub struct SetTransferFunctionRequest {
    pub nodes: Vec<TransferFunctionNodeRequest>,
}

#[derive(Debug, Deserialize)]
pub struct TransferFunctionNodeRequest {
    pub intensity: f64,
    pub color: [u8; 3],
    pub opacity: f64,
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/viewport/create", post(create_viewport))
        .route("/viewport/{id}/bind", post(bind_series))
        .route("/viewport/{id}/slice", post(set_slice))
        .route("/viewport/{id}/window-level", post(set_window_level))
        .route("/viewport/{id}/state", get(get_state))
        .route("/viewport/{id}/render", get(render))
        .route("/viewport/{id}/render-mpr", post(render_mpr))
        .route("/viewport/{id}/render-3d", post(render_3d))
        .route("/viewport/{id}/mpr-slice", post(set_mpr_slice))
        .route("/viewport/{id}/camera", post(set_camera))
        .route("/viewport/{id}/transfer-function", post(set_transfer_function))
}

/// POST /api/v1/viewport/create
async fn create_viewport(
    State(state): State<AppState>,
    Json(request): Json<CreateViewportRequest>,
) -> Result<Json<CreateViewportResponse>> {
    let mut manager = state.viewport_manager.write();
    let viewport_id = manager.create_viewport(request.purpose);

    Ok(Json(CreateViewportResponse { viewport_id }))
}

/// POST /api/v1/viewport/{id}/bind
async fn bind_series(
    State(state): State<AppState>,
    Path(viewport_id): Path<Uuid>,
    Json(request): Json<BindSeriesRequest>,
) -> Result<Json<SuccessResponse>> {
    // Get series data from DICOM store
    let series_data = {
        let store = state.dicom_store.read();
        store.get_series_data(request.study_id, &request.series_uid)?
    };

    // Bind to viewport
    let mut manager = state.viewport_manager.write();
    manager.bind_series(
        viewport_id,
        request.study_id,
        request.series_uid,
        series_data,
    )?;

    Ok(Json(SuccessResponse {
        status: "ok".to_string(),
    }))
}

/// POST /api/v1/viewport/{id}/slice
async fn set_slice(
    State(state): State<AppState>,
    Path(viewport_id): Path<Uuid>,
    Json(request): Json<SetSliceRequest>,
) -> Result<Json<SuccessResponse>> {
    let mut manager = state.viewport_manager.write();
    manager.set_slice(viewport_id, request.index)?;

    Ok(Json(SuccessResponse {
        status: "ok".to_string(),
    }))
}

/// POST /api/v1/viewport/{id}/window-level
async fn set_window_level(
    State(state): State<AppState>,
    Path(viewport_id): Path<Uuid>,
    Json(request): Json<SetWindowLevelRequest>,
) -> Result<Json<SuccessResponse>> {
    let mut manager = state.viewport_manager.write();
    manager.set_window_level(viewport_id, request.center, request.width)?;

    Ok(Json(SuccessResponse {
        status: "ok".to_string(),
    }))
}

/// GET /api/v1/viewport/{id}/state
async fn get_state(
    State(state): State<AppState>,
    Path(viewport_id): Path<Uuid>,
) -> Result<Json<ViewportStateResponse>> {
    let manager = state.viewport_manager.read();
    let viewport = manager.get_viewport(viewport_id)?;

    Ok(Json(ViewportStateResponse {
        id: viewport.id,
        purpose: viewport.purpose.clone(),
        bound_series: viewport.bound_series.as_ref().map(|bs| BoundSeriesInfo {
            study_id: bs.study_id,
            series_uid: bs.series_uid.clone(),
        }),
        slice_index: viewport.slice_index,
        slice_count: viewport.slice_count,
        window_center: viewport.window_center,
        window_width: viewport.window_width,
        image_width: viewport.image_width,
        image_height: viewport.image_height,
    }))
}

/// GET /api/v1/viewport/{id}/render
async fn render(
    State(state): State<AppState>,
    Path(viewport_id): Path<Uuid>,
) -> Result<impl IntoResponse> {
    let manager = state.viewport_manager.read();
    let png_data = manager.render_to_png(viewport_id)?;

    Ok(([(header::CONTENT_TYPE, "image/png")], png_data))
}

/// POST /api/v1/viewport/{id}/render-mpr
async fn render_mpr(
    State(state): State<AppState>,
    Path(viewport_id): Path<Uuid>,
    Json(request): Json<RenderMprRequest>,
) -> Result<impl IntoResponse> {
    let plane = match request.plane.to_lowercase().as_str() {
        "axial" => MprPlane::Axial,
        "sagittal" => MprPlane::Sagittal,
        "coronal" => MprPlane::Coronal,
        _ => MprPlane::Axial,
    };

    // Need write lock since render_mpr_to_png may cache volume data
    let mut manager = state.viewport_manager.write();

    // Optionally set the slice index first
    if let Some(idx) = request.slice_index {
        manager.set_mpr_slice(viewport_id, plane, idx)?;
    }

    let png_data = manager.render_mpr_to_png(viewport_id, plane)?;

    Ok(([(header::CONTENT_TYPE, "image/png")], png_data))
}

/// POST /api/v1/viewport/{id}/render-3d
async fn render_3d(
    State(state): State<AppState>,
    Path(viewport_id): Path<Uuid>,
    Json(request): Json<Render3DRequest>,
) -> Result<impl IntoResponse> {
    // Need write lock since render_3d_auto may cache volume data
    let mut manager = state.viewport_manager.write();

    // Update camera if provided
    if let Some(cam) = request.camera {
        manager.set_camera(viewport_id, Camera3D {
            yaw: cam.yaw,
            pitch: cam.pitch,
            distance: cam.distance,
            target: [0.0, 0.0, 0.0],
        })?;
    }

    // Uses native GPU path tracer when available, else CPU fallback
    let png_data = manager.render_3d_auto(viewport_id, request.width, request.height)?;

    Ok(([(header::CONTENT_TYPE, "image/png")], png_data))
}

/// POST /api/v1/viewport/{id}/mpr-slice
async fn set_mpr_slice(
    State(state): State<AppState>,
    Path(viewport_id): Path<Uuid>,
    Json(request): Json<SetMprSliceRequest>,
) -> Result<Json<SuccessResponse>> {
    let plane = match request.plane.to_lowercase().as_str() {
        "axial" => MprPlane::Axial,
        "sagittal" => MprPlane::Sagittal,
        "coronal" => MprPlane::Coronal,
        _ => MprPlane::Axial,
    };

    let mut manager = state.viewport_manager.write();
    manager.set_mpr_slice(viewport_id, plane, request.slice_index)?;

    Ok(Json(SuccessResponse {
        status: "ok".to_string(),
    }))
}

/// POST /api/v1/viewport/{id}/camera
async fn set_camera(
    State(state): State<AppState>,
    Path(viewport_id): Path<Uuid>,
    Json(request): Json<CameraRequest>,
) -> Result<Json<SuccessResponse>> {
    let mut manager = state.viewport_manager.write();
    manager.set_camera(viewport_id, Camera3D {
        yaw: request.yaw,
        pitch: request.pitch,
        distance: request.distance,
        target: [0.0, 0.0, 0.0],
    })?;

    Ok(Json(SuccessResponse {
        status: "ok".to_string(),
    }))
}

/// POST /api/v1/viewport/{id}/transfer-function
async fn set_transfer_function(
    State(state): State<AppState>,
    Path(viewport_id): Path<Uuid>,
    Json(request): Json<SetTransferFunctionRequest>,
) -> Result<Json<SuccessResponse>> {
    let nodes: Vec<TransferFunctionNode> = request.nodes.into_iter().map(|n| {
        TransferFunctionNode {
            intensity: n.intensity,
            color: n.color,
            opacity: n.opacity,
        }
    }).collect();

    let mut manager = state.viewport_manager.write();
    manager.set_transfer_function(viewport_id, nodes)?;

    Ok(Json(SuccessResponse {
        status: "ok".to_string(),
    }))
}
