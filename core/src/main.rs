//! VibeViewer Core Service
//!
//! Standalone HTTP server providing the Tool API for medical imaging operations.

use std::net::SocketAddr;

use tokio::net::TcpListener;
use tracing::info;
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

use vibeviewer_core::{api, gpu, AppState, Config};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // Initialize tracing with JSON output
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "vibeviewer=debug,tower_http=debug".into()),
        )
        .with(tracing_subscriber::fmt::layer().json())
        .init();

    // Initialize GPU renderer (Metal on Apple Silicon)
    match gpu::init_gpu_renderer() {
        Ok(()) => info!("GPU renderer initialized successfully"),
        Err(e) => tracing::warn!("GPU renderer not available: {} - falling back to CPU", e),
    }

    let config = Config::default();
    let state = AppState::new();

    let app = api::create_router(state);

    let addr: SocketAddr = format!("{}:{}", config.host, config.port).parse()?;
    let listener = TcpListener::bind(addr).await?;

    info!("VibeViewer core service starting on http://{}", addr);

    axum::serve(listener, app).await?;

    Ok(())
}
