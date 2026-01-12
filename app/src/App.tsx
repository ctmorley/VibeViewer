import { useEffect, useState, useCallback } from "react";
import { QuadViewLayout, CameraState, MprPlane } from "./components/QuadViewLayout";
import { Controls } from "./components/Controls";
import { StudyBrowser } from "./components/StudyBrowser";
import { TransferFunctionPanel } from "./components/TransferFunctionPanel";
import { DicomDropZone } from "./components/DicomDropZone";
import { open } from "@tauri-apps/plugin-dialog";

const API_BASE = "http://127.0.0.1:3000/api/v1";

type ViewMode = "quad" | "single-2d" | "single-3d";

interface ViewportState {
  id: string;
  slice_index: number;
  slice_count: number;
  window_center: number;
  window_width: number;
  image_width: number;
  image_height: number;
  bound_series: {
    study_id: string;
    series_uid: string;
  } | null;
}

interface Study {
  id: string;
  patient_id: string | null;
  study_description: string | null;
  series_count: number;
}

interface TransferFunctionNode {
  intensity: number;
  color: [number, number, number];
  opacity: number;
}

function App() {
  const [viewMode, setViewMode] = useState<ViewMode>("quad");
  const [volumeViewportId, setVolumeViewportId] = useState<string | null>(null);
  const [axialViewportId, setAxialViewportId] = useState<string | null>(null);
  const [sagittalViewportId, setSagittalViewportId] = useState<string | null>(null);
  const [coronalViewportId, setCoronalViewportId] = useState<string | null>(null);
  const [viewportState, setViewportState] = useState<ViewportState | null>(null);
  const [studies, setStudies] = useState<Study[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [isImporting, setIsImporting] = useState(false);
  const [transferFunction, setTransferFunction] = useState<TransferFunctionNode[]>([
    { intensity: -1024, color: [0, 0, 0], opacity: 0 },
    { intensity: -500, color: [139, 90, 43], opacity: 0 },
    { intensity: -100, color: [255, 200, 150], opacity: 0.1 },
    { intensity: 0, color: [255, 220, 180], opacity: 0.3 },
    { intensity: 300, color: [255, 255, 255], opacity: 0.8 },
    { intensity: 1500, color: [255, 255, 255], opacity: 1.0 },
  ]);
  const [_camera, setCamera] = useState<CameraState>({
    yaw: 0,
    pitch: 0,
    distance: 2.0,
    targetX: 0,
    targetY: 0,
    targetZ: 0,
  });

  // Fetch studies on mount
  useEffect(() => {
    fetchStudies();
  }, []);

  // Create all viewports on mount with retry
  useEffect(() => {
    let retryCount = 0;
    const maxRetries = 10;
    const retryDelay = 1000;

    const tryCreateViewports = async () => {
      try {
        await createViewports();
        setError(null);
      } catch {
        retryCount++;
        if (retryCount < maxRetries) {
          console.log(`Retrying viewport creation (${retryCount}/${maxRetries})...`);
          setTimeout(tryCreateViewports, retryDelay);
        }
      }
    };

    tryCreateViewports();
  }, []);

  const fetchStudies = async () => {
    try {
      const res = await fetch(`${API_BASE}/study`);
      if (res.ok) {
        const data = await res.json();
        setStudies(data.studies);
      }
    } catch {
      // Core service might not be running
    }
  };

  const createViewports = async () => {
    try {
      // Create volume viewport
      const volumeRes = await fetch(`${API_BASE}/viewport/create`, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ purpose: "volume-3d" }),
      });
      if (volumeRes.ok) {
        const data = await volumeRes.json();
        setVolumeViewportId(data.viewport_id);
      }

      // Create MPR viewports
      const axialRes = await fetch(`${API_BASE}/viewport/create`, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ purpose: "mpr-axial" }),
      });
      if (axialRes.ok) {
        const data = await axialRes.json();
        setAxialViewportId(data.viewport_id);
      }

      const sagittalRes = await fetch(`${API_BASE}/viewport/create`, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ purpose: "mpr-sagittal" }),
      });
      if (sagittalRes.ok) {
        const data = await sagittalRes.json();
        setSagittalViewportId(data.viewport_id);
      }

      const coronalRes = await fetch(`${API_BASE}/viewport/create`, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ purpose: "mpr-coronal" }),
      });
      if (coronalRes.ok) {
        const data = await coronalRes.json();
        setCoronalViewportId(data.viewport_id);
      }
    } catch (e) {
      setError("Cannot connect to core service. Start it with: cargo run -p vibeviewer-core");
      throw e; // Re-throw for retry mechanism
    }
  };

  const fetchViewportState = useCallback(async (vpId: string) => {
    try {
      const res = await fetch(`${API_BASE}/viewport/${vpId}/state`);
      if (res.ok) {
        const state = await res.json();
        setViewportState(state);
      }
    } catch {
      // Ignore
    }
  }, []);

  const bindSeries = async (studyId: string, seriesUid: string) => {
    const viewportIds = [volumeViewportId, axialViewportId, sagittalViewportId, coronalViewportId];

    for (const vpId of viewportIds) {
      if (!vpId) continue;
      try {
        await fetch(`${API_BASE}/viewport/${vpId}/bind`, {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ study_id: studyId, series_uid: seriesUid }),
        });
      } catch (e) {
        console.error("Failed to bind series to viewport", vpId, e);
      }
    }

    if (axialViewportId) {
      await fetchViewportState(axialViewportId);
    }
    setError(null);
  };

  const setWindowLevel = async (center: number, width: number) => {
    const viewportIds = [axialViewportId, sagittalViewportId, coronalViewportId];

    for (const vpId of viewportIds) {
      if (!vpId) continue;
      try {
        await fetch(`${API_BASE}/viewport/${vpId}/window-level`, {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ center, width }),
        });
      } catch {
        // Ignore
      }
    }

    if (axialViewportId) {
      await fetchViewportState(axialViewportId);
    }
  };

  const handleCameraUpdate = useCallback((newCamera: CameraState) => {
    setCamera(newCamera);
  }, []);

  const handleMprSliceChange = useCallback((plane: MprPlane, index: number) => {
    console.log(`MPR ${plane} slice changed to ${index}`);
  }, []);

  const handleTransferFunctionChange = useCallback((tf: TransferFunctionNode[]) => {
    setTransferFunction(tf);
    // TODO: Send transfer function to backend
  }, []);

  // Quick import from drag-and-drop - imports and immediately displays MPR slices
  const quickImport = useCallback(async (paths: string[]) => {
    if (paths.length === 0) return;

    setIsImporting(true);
    setError(null);

    try {
      console.log("Quick importing paths:", paths);
      // Use quick-import endpoint that returns first series ready for binding
      const res = await fetch(`${API_BASE}/study/quick-import`, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ paths, recursive: true }),
      });

      if (!res.ok) {
        const err = await res.json();
        setError(err.message || "Import failed");
        return;
      }

      const data = await res.json();
      console.log("Import result:", data);
      await fetchStudies();

      // Automatically bind the first series to all viewports
      if (data.first_series_uid && data.study_id) {
        await bindSeries(data.study_id, data.first_series_uid);
      }
    } catch (e) {
      console.error("Quick import failed:", e);
      setError("Failed to import DICOM files");
    } finally {
      setIsImporting(false);
    }
  }, [volumeViewportId, axialViewportId, sagittalViewportId, coronalViewportId]);

  // Open folder picker dialog
  const openFolderPicker = useCallback(async () => {
    try {
      const selected = await open({
        directory: true,
        multiple: false,
        title: "Select DICOM Folder",
      });

      if (selected) {
        console.log("Selected folder:", selected);
        await quickImport([selected as string]);
      }
    } catch (e) {
      console.error("Folder picker error:", e);
      setError("Failed to open folder picker");
    }
  }, [quickImport]);

  return (
    <div className="app">
      <header className="header">
        <h1>VibeViewer</h1>
        <div className="view-mode-toggle">
          <button
            className={viewMode === "quad" ? "active" : ""}
            onClick={() => setViewMode("quad")}
          >
            Quad View
          </button>
          <button
            className={viewMode === "single-3d" ? "active" : ""}
            onClick={() => setViewMode("single-3d")}
          >
            3D Only
          </button>
          <button
            className={viewMode === "single-2d" ? "active" : ""}
            onClick={() => setViewMode("single-2d")}
          >
            2D Only
          </button>
        </div>
        {error && <span className="error">{error}</span>}
      </header>

      <div className="main">
        <aside className="sidebar">
          <StudyBrowser
            studies={studies}
            onSelectSeries={bindSeries}
            onOpenFolder={openFolderPicker}
          />
        </aside>

        <main className="viewport-container">
          <DicomDropZone onImport={quickImport} isLoading={isImporting}>
            {viewMode === "quad" && (
              <QuadViewLayout
                volumeViewportId={volumeViewportId}
                axialViewportId={axialViewportId}
                sagittalViewportId={sagittalViewportId}
                coronalViewportId={coronalViewportId}
                onCameraUpdate={handleCameraUpdate}
                onMprSliceChange={handleMprSliceChange}
              />
            )}
            {!volumeViewportId && !isImporting && (
              <div className="empty-state">
                <p>Drag and drop DICOM files or folders here</p>
                <button className="folder-picker-btn" onClick={openFolderPicker}>
                  Open Folder
                </button>
                <p className="hint">Or use the sidebar to import studies</p>
              </div>
            )}
          </DicomDropZone>
        </main>

        <aside className="controls">
          {viewportState && (
            <Controls
              sliceIndex={viewportState.slice_index}
              sliceCount={viewportState.slice_count}
              windowCenter={viewportState.window_center}
              windowWidth={viewportState.window_width}
              onSliceChange={() => {}}
              onWindowLevelChange={setWindowLevel}
            />
          )}
          <TransferFunctionPanel
            nodes={transferFunction}
            onChange={handleTransferFunctionChange}
          />
        </aside>
      </div>
    </div>
  );
}

export default App;
