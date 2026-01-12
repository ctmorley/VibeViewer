# VibeViewer

Agent-first enterprise medical imaging viewer with native GPU rendering.

## Architecture

- **Rust core**: Tool API (axum), DICOM parsing (dicom-rs), state management
- **C++ renderer**: Grenzwert/Diligent Engine for GPU volume rendering
- **Tauri + React**: Desktop shell and UI

## Prerequisites

### Rust
```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source ~/.cargo/env
```

### C++ Build Tools
- **macOS**: `xcode-select --install`
- **Windows**: Visual Studio 2022 with C++ workload
- **Linux**: `sudo apt install build-essential cmake`

### CMake
```bash
# macOS
brew install cmake

# Linux
sudo apt install cmake

# Windows
# Download from https://cmake.org/download/
```

## Building

### Rust Core Service
```bash
# Check compilation
cargo check --workspace

# Build debug
cargo build --workspace

# Build release
cargo build --workspace --release

# Run core service
cargo run -p vibeviewer-core
```

### C++ Renderer

The renderer uses Grenzwert (Diligent Engine) for GPU volume rendering.

```bash
# Initialize Grenzwert submodules (requires ~2GB disk space)
cd renderer/grenzwert
git submodule update --init --recursive

# Build renderer
cd ../..
mkdir -p renderer/build && cd renderer/build
cmake ..
cmake --build .
```

**Note**: If disk space is limited, the stub renderer will be built automatically. The 2D slice viewer (Rust/CPU) works without Grenzwert.

### Full Build (both)
```bash
./scripts/build.sh
```

## Running

### Start Core Service
```bash
cargo run -p vibeviewer-core
```

The service runs on `http://127.0.0.1:3000` by default.

### Test Endpoints
```bash
# Health check
curl http://localhost:3000/api/v1/health

# List capabilities
curl http://localhost:3000/api/v1/capabilities

# Import a DICOM study
curl -X POST http://localhost:3000/api/v1/study/import \
  -H "Content-Type: application/json" \
  -d '{"path": "/path/to/dicom/folder"}'
```

## Project Structure

```
/core              — Rust service + tool APIs
  /src
    /api           — axum HTTP routes
    /dicom         — dicom-rs parsing
    /viewport      — viewport state management
    /bridge        — C++ FFI bindings
/renderer          — C++ Grenzwert integration
  /grenzwert       — Git submodule
  /vibeviewer      — Custom viewer components
  /ffi             — C API for Rust interop
/app               — Tauri + React shell
/toolspec          — OpenAPI schemas
/docs              — Architecture documentation
/testdata          — Sample DICOM files
```

## Tool API

### System
- `GET /api/v1/health` — Health check
- `GET /api/v1/capabilities` — List available tools

### Study Lifecycle
- `POST /api/v1/study/import` — Import DICOM study
- `GET /api/v1/study` — List studies
- `GET /api/v1/study/{id}` — Get study metadata

### Viewport Control
- `POST /api/v1/viewport/create` — Create viewport
- `POST /api/v1/viewport/{id}/bind` — Bind series
- `POST /api/v1/viewport/{id}/slice` — Set slice index
- `POST /api/v1/viewport/{id}/window-level` — Set window/level
- `GET /api/v1/viewport/{id}/render` — Render to PNG
- `GET /api/v1/viewport/{id}/state` — Get viewport state

## License

MIT
