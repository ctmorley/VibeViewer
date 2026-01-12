//! Error types for the VibeViewer core service

use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Result type alias for VibeViewer operations
pub type Result<T> = std::result::Result<T, Error>;

/// Error codes for structured error responses
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    // General errors
    InternalError,
    InvalidRequest,
    NotFound,

    // DICOM errors
    DicomParseFailed,
    DicomNotFound,
    StudyNotFound,
    SeriesNotFound,
    InstanceNotFound,

    // Viewport errors
    ViewportNotFound,
    ViewportNotBound,
    InvalidSliceIndex,
    RenderFailed,
}

/// Main error type for VibeViewer
#[derive(Debug, Error)]
pub enum Error {
    #[error("Internal error: {0}")]
    Internal(String),

    #[error("Invalid request: {0}")]
    InvalidRequest(String),

    #[error("Not found: {0}")]
    NotFound(String),

    #[error("DICOM parse error: {0}")]
    DicomParse(String),

    #[error("Study not found: {0}")]
    StudyNotFound(String),

    #[error("Series not found: {0}")]
    SeriesNotFound(String),

    #[error("Viewport not found: {0}")]
    ViewportNotFound(String),

    #[error("Viewport not bound to series")]
    ViewportNotBound,

    #[error("Invalid slice index: {index} (max: {max})")]
    InvalidSliceIndex { index: u32, max: u32 },

    #[error("Render failed: {0}")]
    RenderFailed(String),

    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
}

impl Error {
    /// Get the error code for this error
    pub fn code(&self) -> ErrorCode {
        match self {
            Error::Internal(_) => ErrorCode::InternalError,
            Error::InvalidRequest(_) => ErrorCode::InvalidRequest,
            Error::NotFound(_) => ErrorCode::NotFound,
            Error::DicomParse(_) => ErrorCode::DicomParseFailed,
            Error::StudyNotFound(_) => ErrorCode::StudyNotFound,
            Error::SeriesNotFound(_) => ErrorCode::SeriesNotFound,
            Error::ViewportNotFound(_) => ErrorCode::ViewportNotFound,
            Error::ViewportNotBound => ErrorCode::ViewportNotBound,
            Error::InvalidSliceIndex { .. } => ErrorCode::InvalidSliceIndex,
            Error::RenderFailed(_) => ErrorCode::RenderFailed,
            Error::Io(_) => ErrorCode::InternalError,
        }
    }

    /// Get the HTTP status code for this error
    pub fn status_code(&self) -> StatusCode {
        match self {
            Error::Internal(_) | Error::Io(_) => StatusCode::INTERNAL_SERVER_ERROR,
            Error::InvalidRequest(_) | Error::InvalidSliceIndex { .. } => StatusCode::BAD_REQUEST,
            Error::NotFound(_)
            | Error::StudyNotFound(_)
            | Error::SeriesNotFound(_)
            | Error::ViewportNotFound(_) => StatusCode::NOT_FOUND,
            Error::DicomParse(_) => StatusCode::UNPROCESSABLE_ENTITY,
            Error::ViewportNotBound | Error::RenderFailed(_) => StatusCode::BAD_REQUEST,
        }
    }
}

/// API error response format
#[derive(Debug, Serialize, Deserialize)]
pub struct ErrorResponse {
    pub code: ErrorCode,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details: Option<serde_json::Value>,
}

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        let status = self.status_code();
        let body = ErrorResponse {
            code: self.code(),
            message: self.to_string(),
            details: None,
        };
        (status, Json(body)).into_response()
    }
}
