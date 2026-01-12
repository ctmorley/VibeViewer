import { useRef, useEffect, useCallback, useState } from "react";

interface QuadViewLayoutProps {
  volumeViewportId: string | null;
  axialViewportId: string | null;
  sagittalViewportId: string | null;
  coronalViewportId: string | null;
  onCameraUpdate: (camera: CameraState) => void;
  onMprSliceChange: (plane: MprPlane, index: number) => void;
}

export interface CameraState {
  yaw: number;
  pitch: number;
  distance: number;
  targetX: number;
  targetY: number;
  targetZ: number;
}

export type MprPlane = "axial" | "sagittal" | "coronal";

const API_BASE = "http://127.0.0.1:3000/api/v1";

export function QuadViewLayout({
  volumeViewportId,
  axialViewportId,
  sagittalViewportId,
  coronalViewportId,
  onCameraUpdate,
  onMprSliceChange,
}: QuadViewLayoutProps) {
  return (
    <div className="quad-view-layout">
      <div className="quad-view-grid">
        <div className="quad-panel volume-3d">
          <div className="panel-label">3D Volume</div>
          <Volume3DViewport
            viewportId={volumeViewportId}
            onCameraUpdate={onCameraUpdate}
          />
        </div>
        <div className="quad-panel mpr-axial">
          <div className="panel-label">Axial</div>
          <MprViewport
            viewportId={axialViewportId}
            plane="axial"
            onSliceChange={(idx) => onMprSliceChange("axial", idx)}
          />
        </div>
        <div className="quad-panel mpr-sagittal">
          <div className="panel-label">Sagittal</div>
          <MprViewport
            viewportId={sagittalViewportId}
            plane="sagittal"
            onSliceChange={(idx) => onMprSliceChange("sagittal", idx)}
          />
        </div>
        <div className="quad-panel mpr-coronal">
          <div className="panel-label">Coronal</div>
          <MprViewport
            viewportId={coronalViewportId}
            plane="coronal"
            onSliceChange={(idx) => onMprSliceChange("coronal", idx)}
          />
        </div>
      </div>
    </div>
  );
}

// Orbit camera controller matching WebGPU/Grenzwert exactly
interface OrbitState {
  yaw: number;
  pitch: number;
  distance: number;
  targetYaw: number;
  targetPitch: number;
  targetDistance: number;
  isDragging: boolean;
  lastMouseX: number;
  lastMouseY: number;
}

const ROTATE_SPEED = 5.0;
const ZOOM_SPEED = 0.5;
const SMOOTH_ROT = 10.0;
const SMOOTH_ZOOM = 10.0;
const MIN_DISTANCE = 0.1;

function lerp(a: number, b: number, t: number): number {
  return a + (b - a) * t;
}

interface Volume3DViewportProps {
  viewportId: string | null;
  onCameraUpdate: (camera: CameraState) => void;
}

function Volume3DViewport({ viewportId, onCameraUpdate }: Volume3DViewportProps) {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const [imageUrl, setImageUrl] = useState<string | null>(null);
  const [isRendering, setIsRendering] = useState(false);
  const orbitRef = useRef<OrbitState>({
    yaw: 0,
    pitch: 0,
    distance: 2.0,
    targetYaw: 0,
    targetPitch: 0,
    targetDistance: 2.0,
    isDragging: false,
    lastMouseX: 0,
    lastMouseY: 0,
  });
  const animationRef = useRef<number>(0);
  const lastTimeRef = useRef<number>(0);
  const needsRenderRef = useRef(true);

  // Animation loop for smooth camera interpolation
  useEffect(() => {
    const animate = (time: number) => {
      const deltaTime = lastTimeRef.current ? (time - lastTimeRef.current) / 1000 : 0.016;
      lastTimeRef.current = time;

      const orbit = orbitRef.current;
      const smoothFactor = 1 - Math.exp(-SMOOTH_ROT * deltaTime);
      const zoomFactor = 1 - Math.exp(-SMOOTH_ZOOM * deltaTime);

      const prevYaw = orbit.yaw;
      const prevPitch = orbit.pitch;
      const prevDistance = orbit.distance;

      orbit.yaw = lerp(orbit.yaw, orbit.targetYaw, smoothFactor);
      orbit.pitch = lerp(orbit.pitch, orbit.targetPitch, smoothFactor);
      orbit.distance = lerp(orbit.distance, orbit.targetDistance, zoomFactor);

      // Check if camera moved significantly
      const moved =
        Math.abs(orbit.yaw - prevYaw) > 0.0001 ||
        Math.abs(orbit.pitch - prevPitch) > 0.0001 ||
        Math.abs(orbit.distance - prevDistance) > 0.0001;

      if (moved) {
        needsRenderRef.current = true;
        onCameraUpdate({
          yaw: orbit.yaw,
          pitch: orbit.pitch,
          distance: orbit.distance,
          targetX: 0,
          targetY: 0,
          targetZ: 0,
        });
      }

      animationRef.current = requestAnimationFrame(animate);
    };

    animationRef.current = requestAnimationFrame(animate);
    return () => cancelAnimationFrame(animationRef.current);
  }, [onCameraUpdate]);

  // Mouse handlers matching WebGPU OrbitCameraController
  const handleMouseDown = useCallback((e: React.MouseEvent) => {
    if (e.button === 0) {
      // Left button
      orbitRef.current.isDragging = true;
      orbitRef.current.lastMouseX = e.clientX;
      orbitRef.current.lastMouseY = e.clientY;
      // Force a render when user starts interacting
      needsRenderRef.current = true;
    }
  }, []);

  const handleMouseMove = useCallback((e: React.MouseEvent) => {
    const orbit = orbitRef.current;
    if (!orbit.isDragging) return;

    const canvas = canvasRef.current;
    if (!canvas) return;

    const rect = canvas.getBoundingClientRect();
    const normalFactor = Math.min(rect.width, rect.height);

    const dX = e.clientX - orbit.lastMouseX;
    const dY = e.clientY - orbit.lastMouseY;

    orbit.targetYaw += (dX / normalFactor) * ROTATE_SPEED;
    orbit.targetPitch += (dY / normalFactor) * ROTATE_SPEED;

    // Clamp pitch to avoid gimbal lock
    orbit.targetPitch = Math.max(-Math.PI / 2 + 0.01, Math.min(Math.PI / 2 - 0.01, orbit.targetPitch));

    orbit.lastMouseX = e.clientX;
    orbit.lastMouseY = e.clientY;
  }, []);

  const handleMouseUp = useCallback(() => {
    orbitRef.current.isDragging = false;
  }, []);

  const handleWheel = useCallback((e: React.WheelEvent) => {
    e.preventDefault();
    const orbit = orbitRef.current;
    orbit.targetDistance = Math.max(
      MIN_DISTANCE,
      orbit.targetDistance + (e.deltaY > 0 ? 1 : -1) * ZOOM_SPEED
    );
  }, []);

  // Render the 3D view (throttled - wait for previous render to complete)
  const render3D = useCallback(async () => {
    if (!viewportId || isRendering) return;

    // Validate camera values before sending
    const orbit = orbitRef.current;
    if (!Number.isFinite(orbit.yaw) || !Number.isFinite(orbit.pitch) || !Number.isFinite(orbit.distance)) {
      console.warn("Invalid camera values, skipping render");
      return;
    }

    setIsRendering(true);
    needsRenderRef.current = false;

    try {
      const res = await fetch(`${API_BASE}/viewport/${viewportId}/render-3d`, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          camera: {
            yaw: orbit.yaw,
            pitch: orbit.pitch,
            distance: orbit.distance,
          },
        }),
      });
      if (res.ok) {
        const blob = await res.blob();
        const url = URL.createObjectURL(blob);
        setImageUrl((prev) => {
          if (prev) URL.revokeObjectURL(prev);
          return url;
        });
      }
    } catch {
      // Ignore render errors
    } finally {
      setIsRendering(false);
      // If camera moved during render, trigger another render
      if (needsRenderRef.current) {
        setTimeout(render3D, 100);
      }
    }
  }, [viewportId, isRendering]);

  // Periodic check to trigger renders when needed
  useEffect(() => {
    const checkRender = () => {
      if (!isRendering && needsRenderRef.current && viewportId) {
        render3D();
      }
    };
    const interval = setInterval(checkRender, 200); // Check every 200ms
    return () => clearInterval(interval);
  }, [isRendering, viewportId, render3D]);

  // Initial render when viewportId becomes available
  useEffect(() => {
    if (viewportId && !isRendering) {
      needsRenderRef.current = true;
    }
  }, [viewportId]);

  // Retry render periodically if we have no image (data may have been bound after initial failure)
  useEffect(() => {
    if (!imageUrl && viewportId && !isRendering) {
      const retryInterval = setInterval(() => {
        needsRenderRef.current = true;
      }, 2000); // Retry every 2 seconds until we get an image
      return () => clearInterval(retryInterval);
    }
  }, [imageUrl, viewportId, isRendering]);

  return (
    <div
      className="volume-viewport"
      onMouseDown={handleMouseDown}
      onMouseMove={handleMouseMove}
      onMouseUp={handleMouseUp}
      onMouseLeave={handleMouseUp}
      onWheel={handleWheel}
    >
      <canvas ref={canvasRef} style={{ display: "none" }} />
      {imageUrl ? (
        <img src={imageUrl} alt="3D Volume" draggable={false} />
      ) : (
        <div className="placeholder">
          <p>3D Volume Renderer</p>
          <p className="hint">Path-traced volume rendering</p>
        </div>
      )}
    </div>
  );
}

interface MprViewportProps {
  viewportId: string | null;
  plane: MprPlane;
  onSliceChange: (index: number) => void;
}

function MprViewport({ viewportId, plane, onSliceChange }: MprViewportProps) {
  const [imageUrl, setImageUrl] = useState<string | null>(null);
  const [sliceIndex, setSliceIndex] = useState(0);
  const [sliceCount, setSliceCount] = useState(0);
  const containerRef = useRef<HTMLDivElement>(null);

  // Fetch MPR slice
  const renderMpr = useCallback(async () => {
    if (!viewportId) return;
    try {
      const res = await fetch(`${API_BASE}/viewport/${viewportId}/render-mpr`, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ plane, slice_index: sliceIndex }),
      });
      if (res.ok) {
        const blob = await res.blob();
        const url = URL.createObjectURL(blob);
        setImageUrl((prev) => {
          if (prev) URL.revokeObjectURL(prev);
          return url;
        });
      }
    } catch {
      // Use regular 2D render as fallback
      try {
        const res = await fetch(`${API_BASE}/viewport/${viewportId}/render`);
        if (res.ok) {
          const blob = await res.blob();
          const url = URL.createObjectURL(blob);
          setImageUrl((prev) => {
            if (prev) URL.revokeObjectURL(prev);
            return url;
          });
        }
      } catch {
        // Ignore
      }
    }
  }, [viewportId, plane, sliceIndex]);

  // Fetch viewport state for slice count
  useEffect(() => {
    if (!viewportId) return;
    fetch(`${API_BASE}/viewport/${viewportId}/state`)
      .then((res) => res.json())
      .then((state) => {
        setSliceCount(state.slice_count || 0);
        setSliceIndex(Math.floor((state.slice_count || 0) / 2));
      })
      .catch(() => {});
  }, [viewportId]);

  useEffect(() => {
    renderMpr();
  }, [renderMpr]);

  // Mouse wheel to scroll slices
  const handleWheel = useCallback(
    (e: React.WheelEvent) => {
      e.preventDefault();
      const delta = e.deltaY > 0 ? 1 : -1;
      const newIndex = Math.max(0, Math.min(sliceCount - 1, sliceIndex + delta));
      if (newIndex !== sliceIndex) {
        setSliceIndex(newIndex);
        onSliceChange(newIndex);
      }
    },
    [sliceIndex, sliceCount, onSliceChange]
  );

  return (
    <div
      ref={containerRef}
      className="mpr-viewport"
      onWheel={handleWheel}
    >
      {imageUrl ? (
        <img src={imageUrl} alt={`${plane} view`} draggable={false} />
      ) : (
        <div className="placeholder">
          <p>{plane.charAt(0).toUpperCase() + plane.slice(1)} MPR</p>
        </div>
      )}
      <div className="slice-indicator">
        {sliceIndex + 1} / {sliceCount}
      </div>
    </div>
  );
}
