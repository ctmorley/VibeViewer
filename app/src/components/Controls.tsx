import { useState, useEffect } from "react";

interface ControlsProps {
  sliceIndex: number;
  sliceCount: number;
  windowCenter: number;
  windowWidth: number;
  onSliceChange: (index: number) => void;
  onWindowLevelChange: (center: number, width: number) => void;
}

export function Controls({
  sliceIndex,
  sliceCount,
  windowCenter,
  windowWidth,
  onSliceChange,
  onWindowLevelChange,
}: ControlsProps) {
  const [localCenter, setLocalCenter] = useState(windowCenter);
  const [localWidth, setLocalWidth] = useState(windowWidth);

  useEffect(() => {
    setLocalCenter(windowCenter);
    setLocalWidth(windowWidth);
  }, [windowCenter, windowWidth]);

  const handleWindowLevelSubmit = () => {
    onWindowLevelChange(localCenter, localWidth);
  };

  return (
    <div className="controls-panel">
      <h3>Slice Navigation</h3>
      <div className="control-group">
        <label>
          Slice: {sliceIndex + 1} / {sliceCount}
        </label>
        <input
          type="range"
          min={0}
          max={sliceCount - 1}
          value={sliceIndex}
          onChange={(e) => onSliceChange(parseInt(e.target.value))}
        />
        <p className="hint">Use ↑↓ arrow keys</p>
      </div>

      <h3>Window / Level</h3>
      <div className="control-group">
        <label>Center (Level)</label>
        <input
          type="number"
          value={localCenter}
          onChange={(e) => setLocalCenter(parseFloat(e.target.value))}
          onBlur={handleWindowLevelSubmit}
          onKeyDown={(e) => e.key === "Enter" && handleWindowLevelSubmit()}
        />
      </div>
      <div className="control-group">
        <label>Width (Window)</label>
        <input
          type="number"
          value={localWidth}
          onChange={(e) => setLocalWidth(parseFloat(e.target.value))}
          onBlur={handleWindowLevelSubmit}
          onKeyDown={(e) => e.key === "Enter" && handleWindowLevelSubmit()}
        />
      </div>

      <h3>Presets</h3>
      <div className="presets">
        <button onClick={() => onWindowLevelChange(40, 400)}>Muscle</button>
        <button onClick={() => onWindowLevelChange(-600, 1500)}>Lung</button>
        <button onClick={() => onWindowLevelChange(300, 1500)}>Bone</button>
        <button onClick={() => onWindowLevelChange(50, 350)}>Brain</button>
      </div>
    </div>
  );
}
