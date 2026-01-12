//! DICOM parsing and study management
//!
//! Uses dicom-rs for parsing DICOM files and managing study/series/instance hierarchy.

use std::collections::HashMap;
use std::path::Path;

use dicom_object::open_file;
use dicom_object::mem::InMemDicomObject;
use uuid::Uuid;

use crate::{Error, Result};

/// Store for imported DICOM studies
#[derive(Debug, Default)]
pub struct DicomStore {
    studies: HashMap<Uuid, Study>,
    /// Map from StudyInstanceUID to our internal UUID
    uid_to_id: HashMap<String, Uuid>,
}

/// A DICOM study containing one or more series
#[derive(Debug, Clone)]
pub struct Study {
    pub id: Uuid,
    pub study_instance_uid: String,
    pub patient_id: Option<String>,
    pub patient_name: Option<String>,
    pub study_date: Option<String>,
    pub study_description: Option<String>,
    pub modality: Option<String>,
    pub series: Vec<Series>,
}

/// A series within a study
#[derive(Debug, Clone)]
pub struct Series {
    pub series_instance_uid: String,
    pub series_number: Option<i32>,
    pub series_description: Option<String>,
    pub modality: Option<String>,
    pub instances: Vec<Instance>,
}

/// A single DICOM instance (image)
#[derive(Debug, Clone)]
pub struct Instance {
    pub sop_instance_uid: String,
    pub instance_number: Option<i32>,
    pub file_path: String,
    pub rows: u32,
    pub columns: u32,
    pub bits_allocated: u16,
    pub bits_stored: u16,
    pub pixel_representation: u16,
    pub photometric_interpretation: String,
    pub rescale_slope: f64,
    pub rescale_intercept: f64,
    pub window_center: Option<f64>,
    pub window_width: Option<f64>,
}

/// Result of importing a study
pub struct ImportResult {
    pub study_id: Uuid,
    pub patient_id: Option<String>,
    pub study_description: Option<String>,
    pub series_count: usize,
    pub instance_count: usize,
}

/// Summary of a study for listing
pub struct StudySummary {
    pub id: Uuid,
    pub patient_id: Option<String>,
    pub study_description: Option<String>,
    pub series_count: usize,
}

/// Series pixel data for binding to viewport
#[derive(Debug, Clone)]
pub struct SeriesData {
    pub series_uid: String,
    pub instances: Vec<InstanceData>,
    pub rows: u32,
    pub columns: u32,
    pub bits_allocated: u16,
    pub default_window_center: f64,
    pub default_window_width: f64,
}

/// Instance data including file path for pixel loading
#[derive(Debug, Clone)]
pub struct InstanceData {
    pub file_path: String,
    pub instance_number: Option<i32>,
    pub rescale_slope: f64,
    pub rescale_intercept: f64,
}

impl DicomStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// Import DICOM files from multiple paths (files or directories)
    pub fn import_from_paths(&mut self, paths: &[String], recursive: bool) -> Result<ImportResult> {
        let mut files: Vec<String> = Vec::new();

        for path_str in paths {
            let path = Path::new(path_str);
            if path.exists() {
                Self::collect_dicom_files(path, recursive, &mut files)?;
            } else {
                tracing::warn!("Path does not exist, skipping: {}", path_str);
            }
        }

        if files.is_empty() {
            return Err(Error::DicomParse("No DICOM files found in provided paths".to_string()));
        }

        self.import_from_file_list(files)
    }

    /// Import a DICOM study from a directory
    pub fn import_study(&mut self, path: &str, recursive: bool) -> Result<ImportResult> {
        let path = Path::new(path);
        if !path.exists() {
            return Err(Error::NotFound(format!("Path does not exist: {}", path.display())));
        }

        let mut files: Vec<String> = Vec::new();
        Self::collect_dicom_files(path, recursive, &mut files)?;

        if files.is_empty() {
            return Err(Error::DicomParse("No DICOM files found".to_string()));
        }

        self.import_from_file_list(files)
    }

    /// Import from a list of file paths
    fn import_from_file_list(&mut self, files: Vec<String>) -> Result<ImportResult> {
        // Parse all files and group by study/series
        let mut study_map: HashMap<String, StudyBuilder> = HashMap::new();

        for file_path in files {
            match self.parse_dicom_file(&file_path) {
                Ok(parsed) => {
                    let study_uid = parsed.study_instance_uid.clone();
                    let builder = study_map.entry(study_uid).or_insert_with(|| {
                        StudyBuilder::new(
                            parsed.study_instance_uid.clone(),
                            parsed.patient_id.clone(),
                            parsed.patient_name.clone(),
                            parsed.study_date.clone(),
                            parsed.study_description.clone(),
                        )
                    });
                    builder.add_instance(parsed);
                }
                Err(e) => {
                    tracing::warn!("Failed to parse DICOM file {}: {}", file_path, e);
                }
            }
        }

        if study_map.is_empty() {
            return Err(Error::DicomParse("No valid DICOM files parsed".to_string()));
        }

        // For now, take the first study (most imports are single-study)
        let (_, builder) = study_map.into_iter().next().unwrap();
        let study = builder.build();

        let result = ImportResult {
            study_id: study.id,
            patient_id: study.patient_id.clone(),
            study_description: study.study_description.clone(),
            series_count: study.series.len(),
            instance_count: study.series.iter().map(|s| s.instances.len()).sum(),
        };

        self.uid_to_id.insert(study.study_instance_uid.clone(), study.id);
        self.studies.insert(study.id, study);

        Ok(result)
    }

    /// Get the first series UID from a study (useful for quick binding after import)
    pub fn get_first_series_uid(&self, study_id: Uuid) -> Result<Option<String>> {
        let study = self.get_study(study_id)?;
        Ok(study.series.first().map(|s| s.series_instance_uid.clone()))
    }

    /// List all imported studies
    pub fn list_studies(&self) -> Vec<StudySummary> {
        self.studies
            .values()
            .map(|s| StudySummary {
                id: s.id,
                patient_id: s.patient_id.clone(),
                study_description: s.study_description.clone(),
                series_count: s.series.len(),
            })
            .collect()
    }

    /// Get a study by ID
    pub fn get_study(&self, id: Uuid) -> Result<&Study> {
        self.studies
            .get(&id)
            .ok_or_else(|| Error::StudyNotFound(id.to_string()))
    }

    /// Get series data for viewport binding
    pub fn get_series_data(&self, study_id: Uuid, series_uid: &str) -> Result<SeriesData> {
        let study = self.get_study(study_id)?;
        let series = study
            .series
            .iter()
            .find(|s| s.series_instance_uid == series_uid)
            .ok_or_else(|| Error::SeriesNotFound(series_uid.to_string()))?;

        if series.instances.is_empty() {
            return Err(Error::SeriesNotFound("Series has no instances".to_string()));
        }

        let first = &series.instances[0];

        // Calculate default window/level from first instance or use defaults
        let (default_center, default_width) = first
            .window_center
            .zip(first.window_width)
            .unwrap_or((40.0, 400.0)); // CT soft tissue defaults

        Ok(SeriesData {
            series_uid: series_uid.to_string(),
            instances: series
                .instances
                .iter()
                .map(|i| InstanceData {
                    file_path: i.file_path.clone(),
                    instance_number: i.instance_number,
                    rescale_slope: i.rescale_slope,
                    rescale_intercept: i.rescale_intercept,
                })
                .collect(),
            rows: first.rows,
            columns: first.columns,
            bits_allocated: first.bits_allocated,
            default_window_center: default_center,
            default_window_width: default_width,
        })
    }

    fn collect_dicom_files(path: &Path, recursive: bool, files: &mut Vec<String>) -> Result<()> {
        if path.is_file() {
            if Self::is_dicom_file(path) {
                files.push(path.to_string_lossy().to_string());
            }
            return Ok(());
        }

        for entry in std::fs::read_dir(path)? {
            let entry = entry?;
            let entry_path = entry.path();

            if entry_path.is_file() && Self::is_dicom_file(&entry_path) {
                files.push(entry_path.to_string_lossy().to_string());
            } else if recursive && entry_path.is_dir() {
                Self::collect_dicom_files(&entry_path, recursive, files)?;
            }
        }

        Ok(())
    }

    fn is_dicom_file(path: &Path) -> bool {
        match path.extension() {
            Some(ext) => ext.eq_ignore_ascii_case("dcm"),
            None => {
                // DICOM files may not have extension, check for DICM magic
                if let Ok(mut file) = std::fs::File::open(path) {
                    use std::io::Read;
                    let mut buf = [0u8; 132];
                    if file.read_exact(&mut buf).is_ok() {
                        return &buf[128..132] == b"DICM";
                    }
                }
                false
            }
        }
    }

    fn parse_dicom_file(&self, path: &str) -> Result<ParsedDicom> {
        let obj = open_file(path).map_err(|e| Error::DicomParse(e.to_string()))?;
        Self::extract_metadata(&obj, path)
    }

    fn extract_metadata(obj: &InMemDicomObject, file_path: &str) -> Result<ParsedDicom> {
        use dicom_dictionary_std::tags;

        let get_string = |tag| -> Option<String> {
            obj.element(tag)
                .ok()
                .and_then(|e| e.to_str().ok().map(|s| s.trim().to_string()))
        };

        let get_int = |tag| -> Option<i32> {
            obj.element(tag)
                .ok()
                .and_then(|e| e.to_int::<i32>().ok())
        };

        let get_u16 = |tag| -> u16 {
            obj.element(tag)
                .ok()
                .and_then(|e| e.to_int::<u16>().ok())
                .unwrap_or(0)
        };

        let get_u32 = |tag| -> u32 {
            obj.element(tag)
                .ok()
                .and_then(|e| e.to_int::<u32>().ok())
                .unwrap_or(0)
        };

        let get_f64 = |tag| -> Option<f64> {
            obj.element(tag)
                .ok()
                .and_then(|e| e.to_float64().ok())
        };

        let study_instance_uid = get_string(tags::STUDY_INSTANCE_UID)
            .ok_or_else(|| Error::DicomParse("Missing StudyInstanceUID".to_string()))?;
        let series_instance_uid = get_string(tags::SERIES_INSTANCE_UID)
            .ok_or_else(|| Error::DicomParse("Missing SeriesInstanceUID".to_string()))?;
        let sop_instance_uid = get_string(tags::SOP_INSTANCE_UID)
            .ok_or_else(|| Error::DicomParse("Missing SOPInstanceUID".to_string()))?;

        Ok(ParsedDicom {
            study_instance_uid,
            series_instance_uid,
            sop_instance_uid,
            patient_id: get_string(tags::PATIENT_ID),
            patient_name: get_string(tags::PATIENT_NAME),
            study_date: get_string(tags::STUDY_DATE),
            study_description: get_string(tags::STUDY_DESCRIPTION),
            series_number: get_int(tags::SERIES_NUMBER),
            series_description: get_string(tags::SERIES_DESCRIPTION),
            modality: get_string(tags::MODALITY),
            instance_number: get_int(tags::INSTANCE_NUMBER),
            rows: get_u32(tags::ROWS),
            columns: get_u32(tags::COLUMNS),
            bits_allocated: get_u16(tags::BITS_ALLOCATED),
            bits_stored: get_u16(tags::BITS_STORED),
            pixel_representation: get_u16(tags::PIXEL_REPRESENTATION),
            photometric_interpretation: get_string(tags::PHOTOMETRIC_INTERPRETATION)
                .unwrap_or_else(|| "MONOCHROME2".to_string()),
            rescale_slope: get_f64(tags::RESCALE_SLOPE).unwrap_or(1.0),
            rescale_intercept: get_f64(tags::RESCALE_INTERCEPT).unwrap_or(0.0),
            window_center: get_f64(tags::WINDOW_CENTER),
            window_width: get_f64(tags::WINDOW_WIDTH),
            file_path: file_path.to_string(),
        })
    }
}

/// Temporary structure for parsing
struct ParsedDicom {
    study_instance_uid: String,
    series_instance_uid: String,
    sop_instance_uid: String,
    patient_id: Option<String>,
    patient_name: Option<String>,
    study_date: Option<String>,
    study_description: Option<String>,
    series_number: Option<i32>,
    series_description: Option<String>,
    modality: Option<String>,
    instance_number: Option<i32>,
    rows: u32,
    columns: u32,
    bits_allocated: u16,
    bits_stored: u16,
    pixel_representation: u16,
    photometric_interpretation: String,
    rescale_slope: f64,
    rescale_intercept: f64,
    window_center: Option<f64>,
    window_width: Option<f64>,
    file_path: String,
}

/// Builder to construct a study from parsed instances
struct StudyBuilder {
    id: Uuid,
    study_instance_uid: String,
    patient_id: Option<String>,
    patient_name: Option<String>,
    study_date: Option<String>,
    study_description: Option<String>,
    modality: Option<String>,
    series_map: HashMap<String, SeriesBuilder>,
}

impl StudyBuilder {
    fn new(
        study_instance_uid: String,
        patient_id: Option<String>,
        patient_name: Option<String>,
        study_date: Option<String>,
        study_description: Option<String>,
    ) -> Self {
        Self {
            id: Uuid::new_v4(),
            study_instance_uid,
            patient_id,
            patient_name,
            study_date,
            study_description,
            modality: None,
            series_map: HashMap::new(),
        }
    }

    fn add_instance(&mut self, parsed: ParsedDicom) {
        if self.modality.is_none() {
            self.modality = parsed.modality.clone();
        }

        let series_uid = parsed.series_instance_uid.clone();
        let builder = self.series_map.entry(series_uid).or_insert_with(|| {
            SeriesBuilder::new(
                parsed.series_instance_uid.clone(),
                parsed.series_number,
                parsed.series_description.clone(),
                parsed.modality.clone(),
            )
        });

        builder.instances.push(Instance {
            sop_instance_uid: parsed.sop_instance_uid,
            instance_number: parsed.instance_number,
            file_path: parsed.file_path,
            rows: parsed.rows,
            columns: parsed.columns,
            bits_allocated: parsed.bits_allocated,
            bits_stored: parsed.bits_stored,
            pixel_representation: parsed.pixel_representation,
            photometric_interpretation: parsed.photometric_interpretation,
            rescale_slope: parsed.rescale_slope,
            rescale_intercept: parsed.rescale_intercept,
            window_center: parsed.window_center,
            window_width: parsed.window_width,
        });
    }

    fn build(self) -> Study {
        let mut series: Vec<Series> = self
            .series_map
            .into_values()
            .map(|b| b.build())
            .collect();

        // Sort series by series number
        series.sort_by(|a, b| a.series_number.cmp(&b.series_number));

        Study {
            id: self.id,
            study_instance_uid: self.study_instance_uid,
            patient_id: self.patient_id,
            patient_name: self.patient_name,
            study_date: self.study_date,
            study_description: self.study_description,
            modality: self.modality,
            series,
        }
    }
}

struct SeriesBuilder {
    series_instance_uid: String,
    series_number: Option<i32>,
    series_description: Option<String>,
    modality: Option<String>,
    instances: Vec<Instance>,
}

impl SeriesBuilder {
    fn new(
        series_instance_uid: String,
        series_number: Option<i32>,
        series_description: Option<String>,
        modality: Option<String>,
    ) -> Self {
        Self {
            series_instance_uid,
            series_number,
            series_description,
            modality,
            instances: Vec::new(),
        }
    }

    fn build(mut self) -> Series {
        // Sort instances by instance number
        self.instances.sort_by(|a, b| a.instance_number.cmp(&b.instance_number));

        Series {
            series_instance_uid: self.series_instance_uid,
            series_number: self.series_number,
            series_description: self.series_description,
            modality: self.modality,
            instances: self.instances,
        }
    }
}
