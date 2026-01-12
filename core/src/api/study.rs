//! Study management API endpoints

use axum::{
    extract::{Path, State},
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{AppState, Error, Result};

/// Request to import a DICOM study
#[derive(Debug, Deserialize)]
pub struct ImportStudyRequest {
    /// Path to directory containing DICOM files
    pub path: String,
    /// Optional: recursively scan subdirectories
    #[serde(default = "default_recursive")]
    pub recursive: bool,
}

/// Request to import from multiple paths (drag-and-drop)
#[derive(Debug, Deserialize)]
pub struct QuickImportRequest {
    /// List of paths (files or directories)
    pub paths: Vec<String>,
    /// Optional: recursively scan subdirectories
    #[serde(default = "default_recursive")]
    pub recursive: bool,
}

/// Response from quick import - includes first series ready for binding
#[derive(Debug, Serialize)]
pub struct QuickImportResponse {
    pub study_id: Uuid,
    pub patient_id: Option<String>,
    pub study_description: Option<String>,
    pub series_count: usize,
    pub instance_count: usize,
    /// First series UID, ready for immediate binding
    pub first_series_uid: Option<String>,
}

fn default_recursive() -> bool {
    true
}

/// Response from study import
#[derive(Debug, Serialize)]
pub struct ImportStudyResponse {
    pub study_id: Uuid,
    pub patient_id: Option<String>,
    pub study_description: Option<String>,
    pub series_count: usize,
    pub instance_count: usize,
}

/// Study metadata
#[derive(Debug, Serialize)]
pub struct StudyResponse {
    pub id: Uuid,
    pub study_instance_uid: String,
    pub patient_id: Option<String>,
    pub patient_name: Option<String>,
    pub study_date: Option<String>,
    pub study_description: Option<String>,
    pub modality: Option<String>,
    pub series: Vec<SeriesInfo>,
}

/// Series information within a study
#[derive(Debug, Serialize)]
pub struct SeriesInfo {
    pub series_instance_uid: String,
    pub series_number: Option<i32>,
    pub series_description: Option<String>,
    pub modality: Option<String>,
    pub instance_count: usize,
}

/// List of studies
#[derive(Debug, Serialize)]
pub struct StudyListResponse {
    pub studies: Vec<StudySummary>,
}

/// Summary info for study listing
#[derive(Debug, Serialize)]
pub struct StudySummary {
    pub id: Uuid,
    pub patient_id: Option<String>,
    pub study_description: Option<String>,
    pub series_count: usize,
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/study/import", post(import_study))
        .route("/study/quick-import", post(quick_import))
        .route("/study", get(list_studies))
        .route("/study/{id}", get(get_study))
}

/// POST /api/v1/study/import
async fn import_study(
    State(state): State<AppState>,
    Json(request): Json<ImportStudyRequest>,
) -> Result<Json<ImportStudyResponse>> {
    let mut store = state.dicom_store.write();
    let result = store.import_study(&request.path, request.recursive)?;

    Ok(Json(ImportStudyResponse {
        study_id: result.study_id,
        patient_id: result.patient_id,
        study_description: result.study_description,
        series_count: result.series_count,
        instance_count: result.instance_count,
    }))
}

/// POST /api/v1/study/quick-import
/// Import from multiple paths and return first series ready for binding
async fn quick_import(
    State(state): State<AppState>,
    Json(request): Json<QuickImportRequest>,
) -> Result<Json<QuickImportResponse>> {
    let mut store = state.dicom_store.write();
    let result = store.import_from_paths(&request.paths, request.recursive)?;
    let first_series_uid = store.get_first_series_uid(result.study_id)?;

    Ok(Json(QuickImportResponse {
        study_id: result.study_id,
        patient_id: result.patient_id,
        study_description: result.study_description,
        series_count: result.series_count,
        instance_count: result.instance_count,
        first_series_uid,
    }))
}

/// GET /api/v1/study
async fn list_studies(State(state): State<AppState>) -> Json<StudyListResponse> {
    let store = state.dicom_store.read();
    let studies = store
        .list_studies()
        .into_iter()
        .map(|s| StudySummary {
            id: s.id,
            patient_id: s.patient_id,
            study_description: s.study_description,
            series_count: s.series_count,
        })
        .collect();

    Json(StudyListResponse { studies })
}

/// GET /api/v1/study/{id}
async fn get_study(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
) -> Result<Json<StudyResponse>> {
    let store = state.dicom_store.read();
    let study = store.get_study(id)?;

    Ok(Json(StudyResponse {
        id: study.id,
        study_instance_uid: study.study_instance_uid.clone(),
        patient_id: study.patient_id.clone(),
        patient_name: study.patient_name.clone(),
        study_date: study.study_date.clone(),
        study_description: study.study_description.clone(),
        modality: study.modality.clone(),
        series: study
            .series
            .iter()
            .map(|s| SeriesInfo {
                series_instance_uid: s.series_instance_uid.clone(),
                series_number: s.series_number,
                series_description: s.series_description.clone(),
                modality: s.modality.clone(),
                instance_count: s.instances.len(),
            })
            .collect(),
    }))
}
