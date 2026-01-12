//! VibeViewer Core - Medical Imaging Viewer Service
//!
//! This crate provides the core functionality for the VibeViewer medical imaging platform:
//! - HTTP Tool API for programmatic access (agents and UI)
//! - DICOM parsing and study management
//! - Viewport state management
//! - Bridge to native C++ renderer (Grenzwert/Diligent)

pub mod api;
pub mod bridge;
pub mod dicom;
pub mod gpu;
pub mod viewport;
pub mod error;

pub use error::{Error, Result};

use std::sync::Arc;
use parking_lot::RwLock;

/// Application state shared across all API handlers
#[derive(Clone)]
pub struct AppState {
    pub dicom_store: Arc<RwLock<dicom::DicomStore>>,
    pub viewport_manager: Arc<RwLock<viewport::ViewportManager>>,
}

impl AppState {
    pub fn new() -> Self {
        Self {
            dicom_store: Arc::new(RwLock::new(dicom::DicomStore::new())),
            viewport_manager: Arc::new(RwLock::new(viewport::ViewportManager::new())),
        }
    }
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}

/// Service configuration
#[derive(Debug, Clone)]
pub struct Config {
    pub host: String,
    pub port: u16,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            host: "127.0.0.1".to_string(),
            port: 3000,
        }
    }
}
