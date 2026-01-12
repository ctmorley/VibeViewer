import { useCallback, useState, useEffect } from "react";

interface DicomDropZoneProps {
  onImport: (paths: string[]) => void;
  isLoading: boolean;
  children: React.ReactNode;
}

// Tauri 2.0 types
interface TauriDragDropEvent {
  payload: {
    type: "enter" | "over" | "drop" | "leave";
    paths?: string[];
    position?: { x: number; y: number };
  };
}

export function DicomDropZone({ onImport, isLoading, children }: DicomDropZoneProps) {
  const [isDragOver, setIsDragOver] = useState(false);

  // Listen for Tauri drag-drop events
  useEffect(() => {
    let unlisten: (() => void) | undefined;

    const setupTauriListener = async () => {
      try {
        // In Tauri 2.0, use getCurrentWebview() for drag-drop events
        const { getCurrentWebview } = await import("@tauri-apps/api/webview");
        const webview = getCurrentWebview();

        unlisten = await webview.onDragDropEvent((event: TauriDragDropEvent) => {
          console.log("Tauri drag event:", event.payload.type, event.payload.paths);
          if (event.payload.type === "enter" || event.payload.type === "over") {
            setIsDragOver(true);
          } else if (event.payload.type === "leave") {
            setIsDragOver(false);
          } else if (event.payload.type === "drop") {
            setIsDragOver(false);
            if (!isLoading && event.payload.paths && event.payload.paths.length > 0) {
              console.log("Tauri drop paths:", event.payload.paths);
              onImport(event.payload.paths);
            }
          }
        });
        console.log("Tauri drag-drop listener registered");
      } catch (e) {
        console.log("Not in Tauri environment, using web fallback", e);
      }
    };

    setupTauriListener();

    return () => {
      if (unlisten) {
        unlisten();
      }
    };
  }, [onImport, isLoading]);

  // Web fallback handlers
  const handleDragEnter = useCallback((e: React.DragEvent) => {
    e.preventDefault();
    e.stopPropagation();
    // Only set drag over if not using Tauri (Tauri handles its own events)
    // @ts-expect-error - Tauri provides __TAURI__ global
    if (!window.__TAURI__) {
      setIsDragOver(true);
    }
  }, []);

  const handleDragLeave = useCallback((e: React.DragEvent) => {
    e.preventDefault();
    e.stopPropagation();
    if (e.currentTarget === e.target) {
      // @ts-expect-error - Tauri provides __TAURI__ global
      if (!window.__TAURI__) {
        setIsDragOver(false);
      }
    }
  }, []);

  const handleDragOver = useCallback((e: React.DragEvent) => {
    e.preventDefault();
    e.stopPropagation();
  }, []);

  const handleDrop = useCallback(
    async (e: React.DragEvent) => {
      e.preventDefault();
      e.stopPropagation();
      setIsDragOver(false);

      // In Tauri, the onDragDropEvent handles this
      // @ts-expect-error - Tauri provides __TAURI__ global
      if (window.__TAURI__) {
        return;
      }

      if (isLoading) return;

      const paths: string[] = [];

      // For web, try to get paths from items
      const items = e.dataTransfer.items;
      for (let i = 0; i < items.length; i++) {
        const item = items[i];
        if (item.kind === "file") {
          const entry = item.webkitGetAsEntry?.();
          if (entry) {
            // @ts-expect-error - fullPath may exist
            const path = entry.fullPath || entry.name;
            paths.push(path);
          } else {
            const file = item.getAsFile();
            if (file) {
              paths.push(file.name);
            }
          }
        }
      }

      // Also check for plain text paths
      if (paths.length === 0) {
        const text = e.dataTransfer.getData("text/plain");
        if (text) {
          paths.push(text.trim());
        }
      }

      if (paths.length > 0) {
        onImport(paths);
      }
    },
    [onImport, isLoading]
  );

  return (
    <div
      className={`dicom-drop-zone ${isDragOver ? "drag-over" : ""} ${isLoading ? "loading" : ""}`}
      onDragEnter={handleDragEnter}
      onDragLeave={handleDragLeave}
      onDragOver={handleDragOver}
      onDrop={handleDrop}
    >
      {children}
      {isDragOver && (
        <div className="drop-overlay">
          <div className="drop-message">
            <svg viewBox="0 0 24 24" width="48" height="48" fill="currentColor">
              <path d="M19.35 10.04C18.67 6.59 15.64 4 12 4 9.11 4 6.6 5.64 5.35 8.04 2.34 8.36 0 10.91 0 14c0 3.31 2.69 6 6 6h13c2.76 0 5-2.24 5-5 0-2.64-2.05-4.78-4.65-4.96zM14 13v4h-4v-4H7l5-5 5 5h-3z"/>
            </svg>
            <p>Drop DICOM files or folders here</p>
          </div>
        </div>
      )}
      {isLoading && (
        <div className="loading-overlay">
          <div className="spinner" />
          <p>Importing DICOM data...</p>
        </div>
      )}
    </div>
  );
}
