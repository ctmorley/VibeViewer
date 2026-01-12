# Phase 1 Prompts for Claude Code

Copy these prompts sequentially into Claude Code. Wait for each to complete before moving to the next.

---

## 1. Scaffold the Repository

```
Create the full repo structure per CLAUDE.md:

1. Initialize a Cargo workspace at the root with members: core, renderer
2. Create /core as a Rust library + binary crate
3. Create /renderer as a Rust library crate  
4. Create empty directories: /app, /toolspec, /docs, /testdata
5. Add a root .gitignore for Rust + Node + macOS/Windows artifacts
6. Add workspace-level Cargo.toml with shared dependencies: tokio, serde, thiserror

Keep deps minimal for now. We'll add more as needed.
```

---

## 2. Core Service Scaffold + Health Endpoint

```
In /core, set up an axum HTTP server:

1. Add dependencies: axum, tokio (full features), serde, serde_json, tracing, tracing-subscriber
2. Create src/main.rs that starts the server on 127.0.0.1:3000
3. Implement GET /api/v1/health returning { "status": "ok", "version": "0.1.0" }
4. Implement GET /api/v1/capabilities returning a list of available tool endpoints (just health for now)
5. Add structured JSON error responses using a custom error type
6. Initialize tracing with JSON output

Use proper error handling throughout—no unwrap().
```

---

## 3. Create Tool Schemas

```
In /toolspec, create OpenAPI 3.1 schemas for the v1 API:

1. Create openapi.yaml with info, servers (localhost:3000), and paths
2. Define schemas for:
   - HealthResponse
   - CapabilitiesResponse  
   - StudyImportRequest / StudyImportResponse
   - ViewportCreateRequest / ViewportCreateResponse
   - WindowLevelRequest
   - SliceRequest
   - ErrorResponse (code, message, details)

3. Document all endpoints from CLAUDE.md Tool API section
4. Mark required fields appropriately
5. Add examples for each schema

This is the contract—implementation must match these schemas exactly.
```

---

## 4. DICOM Import + Series Indexing

```
Add DICOM support to /core:

1. Add dicom-rs dependencies: dicom-object, dicom-parser, dicom-dictionary-std
2. Create src/dicom/mod.rs with a DicomStore struct that holds indexed studies
3. Implement study.import(path):
   - Recursively scan directory for .dcm files
   - Parse each file, extract: StudyInstanceUID, SeriesInstanceUID, SOPInstanceUID, Modality, PatientID, rows/cols, bits allocated
   - Index by study → series → instances
   - Return StudyImportResponse with study_id and series count

4. Implement GET /api/v1/study/{id} to retrieve study metadata
5. Store the DicomStore in axum state (Arc<RwLock<DicomStore>>)
6. Add unit tests with a sample DICOM file path (we'll add testdata later)

Handle malformed DICOM gracefully—log and skip, don't panic.
```

---

## 5. Basic Viewport + Pixel Pipeline

```
Implement the viewport system in /core:

1. Create src/viewport/mod.rs with Viewport struct holding:
   - id (uuid)
   - bound series handle (Option)
   - current slice index
   - window center/width
   - pixel buffer (Vec<u8> for now, we'll optimize later)

2. Create ViewportManager to track active viewports

3. Implement these endpoints:
   - POST /api/v1/viewport/create → returns viewport_id
   - POST /api/v1/viewport/{id}/bind → binds a series
   - POST /api/v1/viewport/{id}/slice → sets slice index
   - POST /api/v1/viewport/{id}/window-level → sets center/width
   - GET /api/v1/viewport/{id}/render → returns base64 PNG or raw bytes

4. For render, implement the pixel pipeline:
   - Load raw pixel data from DICOM instance
   - Apply rescale slope/intercept (from DICOM tags)
   - Apply window/level transform
   - Output as 8-bit grayscale

5. Add tests for the window/level math with known values

No GPU yet—CPU pipeline is fine for this step.
```

---

## 6. Tauri App Shell

```
Create the Tauri + React app in /app:

1. Run: npm create tauri-app@latest (use React + TypeScript template)
2. Configure tauri.conf.json:
   - Window title: "Medivis Viewer"
   - Default size: 1400x900
   - Disable devtools in production

3. Create a minimal React UI:
   - App.tsx with a single viewport component
   - ViewportCanvas component that fetches /api/v1/viewport/{id}/render and displays it
   - Arrow key handlers that call /slice endpoint (up/down)
   - Text inputs for window/level that call the endpoint on change

4. Add a useEffect that:
   - Creates a viewport on mount
   - Binds to first available series (if any study imported)
   - Renders initial frame

5. Style minimally with CSS—dark background, centered canvas

The core service must be running separately. UI just calls the HTTP API.
```

---

## 7. Integration Test

```
Create an integration test in /core/tests/:

1. Start the axum server in test mode
2. Import a test DICOM study from /testdata (we need a sample file)
3. Create a viewport
4. Bind the first series
5. Set slice to middle of stack
6. Set window/level to typical CT soft tissue (40/400)
7. Render and verify:
   - Response is valid
   - Image dimensions match expected
   - Pixel values are in valid range

Also create a simple shell script /scripts/smoke-test.sh that:
- Starts the core server
- Runs curl commands against all endpoints
- Prints pass/fail

This validates the full Phase 1 flow.
```

---

## Tips

- If Claude Code hits an error, paste the error and ask it to fix
- Use `/compact` periodically to manage context
- Run `cargo check` frequently to catch issues early
- Commit after each major step: `git add -A && git commit -m "Step N: description"`

## Sample Test DICOM

You'll need a non-PHI DICOM file for testing. Options:
- Download from https://www.dicomlibrary.com (free samples)
- Use pydicom's test files
- Generate synthetic with dcmtk

Place in /testdata/sample-ct/
