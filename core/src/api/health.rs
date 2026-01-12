//! Health and capabilities endpoints

use axum::{routing::get, Json, Router};
use serde::{Deserialize, Serialize};

use crate::AppState;

/// Health check response
#[derive(Debug, Serialize, Deserialize)]
pub struct HealthResponse {
    pub status: String,
    pub version: String,
}

/// Tool capability descriptor
#[derive(Debug, Serialize, Deserialize)]
pub struct ToolCapability {
    pub name: String,
    pub path: String,
    pub method: String,
    pub description: String,
}

/// Capabilities response listing all available tools
#[derive(Debug, Serialize, Deserialize)]
pub struct CapabilitiesResponse {
    pub api_version: String,
    pub tools: Vec<ToolCapability>,
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/health", get(health))
        .route("/capabilities", get(capabilities))
}

/// GET /api/v1/health
async fn health() -> Json<HealthResponse> {
    Json(HealthResponse {
        status: "ok".to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
    })
}

/// GET /api/v1/capabilities
async fn capabilities() -> Json<CapabilitiesResponse> {
    Json(CapabilitiesResponse {
        api_version: "v1".to_string(),
        tools: vec![
            ToolCapability {
                name: "health".to_string(),
                path: "/api/v1/health".to_string(),
                method: "GET".to_string(),
                description: "Check service health status".to_string(),
            },
            ToolCapability {
                name: "capabilities".to_string(),
                path: "/api/v1/capabilities".to_string(),
                method: "GET".to_string(),
                description: "List available tool endpoints".to_string(),
            },
            ToolCapability {
                name: "study.import".to_string(),
                path: "/api/v1/study/import".to_string(),
                method: "POST".to_string(),
                description: "Import a DICOM study from a directory path".to_string(),
            },
            ToolCapability {
                name: "study.get".to_string(),
                path: "/api/v1/study/{id}".to_string(),
                method: "GET".to_string(),
                description: "Get study metadata".to_string(),
            },
            ToolCapability {
                name: "study.list".to_string(),
                path: "/api/v1/study".to_string(),
                method: "GET".to_string(),
                description: "List all imported studies".to_string(),
            },
            ToolCapability {
                name: "viewport.create".to_string(),
                path: "/api/v1/viewport/create".to_string(),
                method: "POST".to_string(),
                description: "Create a new viewport".to_string(),
            },
            ToolCapability {
                name: "viewport.bind".to_string(),
                path: "/api/v1/viewport/{id}/bind".to_string(),
                method: "POST".to_string(),
                description: "Bind a series to a viewport".to_string(),
            },
            ToolCapability {
                name: "viewport.slice".to_string(),
                path: "/api/v1/viewport/{id}/slice".to_string(),
                method: "POST".to_string(),
                description: "Set the current slice index".to_string(),
            },
            ToolCapability {
                name: "viewport.window_level".to_string(),
                path: "/api/v1/viewport/{id}/window-level".to_string(),
                method: "POST".to_string(),
                description: "Set window center and width".to_string(),
            },
            ToolCapability {
                name: "viewport.render".to_string(),
                path: "/api/v1/viewport/{id}/render".to_string(),
                method: "GET".to_string(),
                description: "Render the current viewport state".to_string(),
            },
            ToolCapability {
                name: "viewport.state".to_string(),
                path: "/api/v1/viewport/{id}/state".to_string(),
                method: "GET".to_string(),
                description: "Get current viewport state".to_string(),
            },
        ],
    })
}
