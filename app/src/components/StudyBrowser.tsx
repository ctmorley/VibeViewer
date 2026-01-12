import { useState } from "react";

const API_BASE = "http://127.0.0.1:3000/api/v1";

interface Study {
  id: string;
  patient_id: string | null;
  study_description: string | null;
  series_count: number;
}

interface Series {
  series_instance_uid: string;
  series_number: number | null;
  series_description: string | null;
  modality: string | null;
  instance_count: number;
}

interface StudyDetail {
  id: string;
  study_instance_uid: string;
  patient_id: string | null;
  patient_name: string | null;
  study_date: string | null;
  study_description: string | null;
  modality: string | null;
  series: Series[];
}

interface StudyBrowserProps {
  studies: Study[];
  onSelectSeries: (studyId: string, seriesUid: string) => void;
  onOpenFolder?: () => void;
}

export function StudyBrowser({ studies, onSelectSeries, onOpenFolder }: StudyBrowserProps) {
  const [expandedStudy, setExpandedStudy] = useState<string | null>(null);
  const [studyDetails, setStudyDetails] = useState<Map<string, StudyDetail>>(new Map());

  const fetchStudyDetail = async (studyId: string) => {
    if (studyDetails.has(studyId)) return;
    try {
      const res = await fetch(`${API_BASE}/study/${studyId}`);
      if (res.ok) {
        const detail = await res.json();
        setStudyDetails((prev) => new Map(prev).set(studyId, detail));
      }
    } catch {
      // Ignore
    }
  };

  const handleStudyClick = (studyId: string) => {
    if (expandedStudy === studyId) {
      setExpandedStudy(null);
    } else {
      setExpandedStudy(studyId);
      fetchStudyDetail(studyId);
    }
  };

  return (
    <div className="study-browser">
      <h3>Studies</h3>

      <div className="import-section">
        {onOpenFolder && (
          <button className="open-folder-btn" onClick={onOpenFolder}>
            Open Folder
          </button>
        )}
      </div>

      {studies.length === 0 ? (
        <p className="empty">No studies imported</p>
      ) : (
        <ul className="study-list">
          {studies.map((study) => (
            <li key={study.id} className="study-item">
              <div
                className="study-header"
                onClick={() => handleStudyClick(study.id)}
              >
                <span className="expand-icon">
                  {expandedStudy === study.id ? "▼" : "▶"}
                </span>
                <div className="study-info">
                  <div className="patient-id">
                    {study.patient_id || "Unknown Patient"}
                  </div>
                  <div className="study-desc">
                    {study.study_description || "No description"}
                  </div>
                  <div className="series-count">
                    {study.series_count} series
                  </div>
                </div>
              </div>

              {expandedStudy === study.id && studyDetails.has(study.id) && (
                <ul className="series-list">
                  {studyDetails.get(study.id)!.series.map((series) => (
                    <li
                      key={series.series_instance_uid}
                      className="series-item"
                      onClick={() =>
                        onSelectSeries(study.id, series.series_instance_uid)
                      }
                    >
                      <span className="modality">{series.modality || "?"}</span>
                      <span className="series-desc">
                        {series.series_description ||
                          `Series ${series.series_number || "?"}`}
                      </span>
                      <span className="instance-count">
                        {series.instance_count} images
                      </span>
                    </li>
                  ))}
                </ul>
              )}
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
