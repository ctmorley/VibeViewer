# CLAUDE.md — AI-First Enterprise Medical Imaging Viewer

> **This file is read by Claude Code on every invocation. Keep it current.**

## Project Summary

Building a **high-performance, agent-first enterprise medical imaging viewer** with:
- Rust core owning all pixels and state
- wgpu GPU rendering
- Tauri + React shell
- Versioned tool APIs (agents and UI use the same interface)

## Hard Rules

1. **Native core owns pixels** — No JS/WebView touches pixel buffers
2. **Everything is a tool** — Features are versioned APIs, not UI behaviors
3. **UI is a client** — UI sends commands, core owns state
4. **Deterministic + auditable** — All tool calls logged, support replay
5. **Security at tool boundary** — PHI policy enforced in core, never in prompts

## Tech Stack (Pinned)

| Layer | Technology |
|-------|------------|
| Core service | Rust, tokio, axum |
| Renderer | Rust, wgpu |
| Desktop shell | Tauri |
| UI | React, TypeScript |
| IPC | localhost HTTP + JSON |
| Schemas | OpenAPI / JSON Schema |
| DICOM parsing | dicom-rs |

## Repo Structure

```
/core        — Rust imaging service + tool APIs (cargo library + binary)
/renderer    — wgpu rendering library (cargo library)
/app         — Tauri shell + React UI
/toolspec    — OpenAPI/JSON schemas for all tools
/docs        — ADRs, architecture notes
/testdata    — Non-PHI DICOM samples for testing
```

## Development Phases

### Phase 1 (Current)
1. ✅ Repo scaffold + Rust workspace
2. Core service with health + capabilities endpoints
3. Tool schemas (v1)
4. DICOM import + series indexing
5. 2D viewport render (slice + window/level)
6. Tauri app displaying frames

### Phase 2
- Worklist + study lifecycle UI
- Multi-tier cache + prefetch
- Annotations

### Phase 3
- Agent runtime
- Automated workflows

## Tool API (v1)

### System
- `GET /api/v1/health` — ping
- `GET /api/v1/capabilities` — list available tools

### Study Lifecycle
- `POST /api/v1/study/import` — `{ path, options }`
- `POST /api/v1/study/{id}/open`
- `POST /api/v1/study/{id}/close`

### Series / Viewports
- `POST /api/v1/series/{id}/load` — `{ purpose }`
- `POST /api/v1/viewport/create` — `{ purpose }` → viewport_id
- `POST /api/v1/viewport/{id}/bind` — `{ series_handle }`
- `GET /api/v1/viewport/{id}/state`

### Pixel Controls
- `POST /api/v1/viewport/{id}/window-level` — `{ center, width }`
- `POST /api/v1/viewport/{id}/slice` — `{ index }`
- `POST /api/v1/viewport/{id}/render` → frame data or handle

## Coding Standards

- No `unwrap()` in core paths — use `?` and `thiserror`
- All errors are structured (error code + message + context)
- Schema changes require version bump
- Tests required for all tool implementations
- Benchmark critical paths (decode, render)

## Performance Targets

- First pixel: < 1 second (local study)
- Slice scroll: 60 FPS for 512×512 CT
- No full-frame CPU copies in render loop

## Commands

```bash
# Build everything
cargo build --workspace

# Run core service
cargo run -p core

# Run tests
cargo test --workspace

# Run Tauri app (after Phase 1 complete)
cd app && npm run tauri dev
```

## When Adding Features

1. Define/extend schema in `/toolspec`
2. Implement tool in `/core`
3. Add audit logging
4. Wire to UI if needed
5. Add tests + update this file

---

## Context for Claude Code

When I ask you to implement something:
- Check this file for constraints
- Follow the tool API patterns
- Use proper error handling (no unwrap)
- Add tests alongside implementation
- Keep responses focused on the current task
