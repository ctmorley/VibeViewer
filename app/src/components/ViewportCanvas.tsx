interface ViewportCanvasProps {
  imageUrl: string | null;
  loading: boolean;
}

export function ViewportCanvas({ imageUrl, loading }: ViewportCanvasProps) {
  return (
    <div className="viewport-canvas">
      {loading && <div className="loading">Loading...</div>}
      {imageUrl ? (
        <img src={imageUrl} alt="DICOM slice" draggable={false} />
      ) : (
        <div className="placeholder">
          <p>No image loaded</p>
          <p className="hint">Import a DICOM study and select a series</p>
        </div>
      )}
    </div>
  );
}
