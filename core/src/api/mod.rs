//! HTTP API routes for the VibeViewer Tool API

mod health;
mod study;
mod viewport;

use axum::{
    http::{header, Method},
    Router,
};
use tower_http::{cors::CorsLayer, trace::TraceLayer};

use crate::AppState;

/// Create the main API router with all routes
pub fn create_router(state: AppState) -> Router {
    let cors = CorsLayer::new()
        .allow_origin(tower_http::cors::Any)
        .allow_methods([Method::GET, Method::POST, Method::PUT, Method::DELETE])
        .allow_headers([header::CONTENT_TYPE, header::AUTHORIZATION]);

    Router::new()
        .nest("/api/v1", api_v1_router())
        .layer(TraceLayer::new_for_http())
        .layer(cors)
        .with_state(state)
}

/// API v1 routes
fn api_v1_router() -> Router<AppState> {
    Router::new()
        .merge(health::router())
        .merge(study::router())
        .merge(viewport::router())
}
