import { useRef, useEffect, useCallback } from "react";

interface TransferFunctionNode {
  intensity: number;
  color: [number, number, number];
  opacity: number;
}

interface TransferFunctionPanelProps {
  nodes: TransferFunctionNode[];
  onChange: (nodes: TransferFunctionNode[]) => void;
}

// CT presets matching common clinical windows
const CT_PRESETS = [
  { name: "Muscle", nodes: [
    { intensity: -1024, color: [0, 0, 0] as [number, number, number], opacity: 0 },
    { intensity: -150, color: [80, 40, 20] as [number, number, number], opacity: 0 },
    { intensity: 40, color: [255, 200, 150] as [number, number, number], opacity: 0.3 },
    { intensity: 80, color: [255, 220, 180] as [number, number, number], opacity: 0.6 },
    { intensity: 300, color: [255, 255, 255] as [number, number, number], opacity: 0.8 },
  ]},
  { name: "Bone", nodes: [
    { intensity: -1024, color: [0, 0, 0] as [number, number, number], opacity: 0 },
    { intensity: 200, color: [80, 60, 40] as [number, number, number], opacity: 0 },
    { intensity: 400, color: [200, 180, 160] as [number, number, number], opacity: 0.3 },
    { intensity: 1000, color: [255, 255, 240] as [number, number, number], opacity: 0.9 },
    { intensity: 2000, color: [255, 255, 255] as [number, number, number], opacity: 1.0 },
  ]},
  { name: "Lung", nodes: [
    { intensity: -1024, color: [0, 0, 20] as [number, number, number], opacity: 0 },
    { intensity: -900, color: [20, 40, 80] as [number, number, number], opacity: 0.1 },
    { intensity: -500, color: [100, 120, 140] as [number, number, number], opacity: 0.3 },
    { intensity: -200, color: [180, 160, 140] as [number, number, number], opacity: 0.5 },
    { intensity: 0, color: [255, 220, 180] as [number, number, number], opacity: 0.7 },
  ]},
  { name: "Angio", nodes: [
    { intensity: -1024, color: [0, 0, 0] as [number, number, number], opacity: 0 },
    { intensity: 0, color: [40, 20, 20] as [number, number, number], opacity: 0 },
    { intensity: 100, color: [180, 60, 60] as [number, number, number], opacity: 0.2 },
    { intensity: 200, color: [255, 100, 80] as [number, number, number], opacity: 0.6 },
    { intensity: 400, color: [255, 200, 180] as [number, number, number], opacity: 0.9 },
  ]},
];

export function TransferFunctionPanel({ nodes, onChange }: TransferFunctionPanelProps) {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const histogramRef = useRef<HTMLCanvasElement>(null);

  // Draw the transfer function gradient
  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;

    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    const width = canvas.width;
    const height = canvas.height;

    // Create gradient from nodes
    const gradient = ctx.createLinearGradient(0, 0, width, 0);

    // Normalize intensity range to [0, 1]
    const minIntensity = nodes[0]?.intensity ?? -1024;
    const maxIntensity = nodes[nodes.length - 1]?.intensity ?? 3071;
    const range = maxIntensity - minIntensity;

    nodes.forEach((node) => {
      const t = (node.intensity - minIntensity) / range;
      const [r, g, b] = node.color;
      gradient.addColorStop(Math.max(0, Math.min(1, t)), `rgb(${r}, ${g}, ${b})`);
    });

    ctx.fillStyle = gradient;
    ctx.fillRect(0, 0, width, height);
  }, [nodes]);

  // Draw opacity curve
  const drawOpacityCurve = useCallback(() => {
    const canvas = histogramRef.current;
    if (!canvas) return;

    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    const width = canvas.width;
    const height = canvas.height;

    // Clear
    ctx.fillStyle = "#2d2d2d";
    ctx.fillRect(0, 0, width, height);

    if (nodes.length < 2) return;

    // Normalize intensity range
    const minIntensity = nodes[0].intensity;
    const maxIntensity = nodes[nodes.length - 1].intensity;
    const range = maxIntensity - minIntensity;

    // Draw opacity curve
    ctx.beginPath();
    ctx.strokeStyle = "#3b82f6";
    ctx.lineWidth = 2;

    nodes.forEach((node, i) => {
      const x = ((node.intensity - minIntensity) / range) * width;
      const y = height - node.opacity * height;

      if (i === 0) {
        ctx.moveTo(x, y);
      } else {
        ctx.lineTo(x, y);
      }
    });

    ctx.stroke();

    // Draw control points
    nodes.forEach((node) => {
      const x = ((node.intensity - minIntensity) / range) * width;
      const y = height - node.opacity * height;

      ctx.beginPath();
      ctx.fillStyle = "#3b82f6";
      ctx.arc(x, y, 5, 0, Math.PI * 2);
      ctx.fill();

      ctx.beginPath();
      ctx.strokeStyle = "#fff";
      ctx.lineWidth = 1;
      ctx.arc(x, y, 5, 0, Math.PI * 2);
      ctx.stroke();
    });
  }, [nodes]);

  useEffect(() => {
    drawOpacityCurve();
  }, [drawOpacityCurve]);

  const applyPreset = (preset: typeof CT_PRESETS[0]) => {
    onChange(preset.nodes);
  };

  return (
    <div className="transfer-function-panel">
      <h3>Transfer Function</h3>

      <div className="tf-presets">
        {CT_PRESETS.map((preset) => (
          <button key={preset.name} onClick={() => applyPreset(preset)}>
            {preset.name}
          </button>
        ))}
      </div>

      <div className="tf-gradient-container">
        <canvas
          ref={canvasRef}
          width={200}
          height={24}
          className="tf-gradient-canvas"
        />
      </div>

      <div className="tf-opacity-container">
        <canvas
          ref={histogramRef}
          width={200}
          height={60}
          className="tf-opacity-canvas"
        />
      </div>

      <div className="tf-info">
        <span className="tf-label">Drag points to adjust opacity curve</span>
      </div>
    </div>
  );
}
