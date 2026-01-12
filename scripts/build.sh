#!/bin/bash
set -e

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_DIR="$(dirname "$SCRIPT_DIR")"

echo "=== Building VibeViewer ==="
echo "Project directory: $PROJECT_DIR"

# Build C++ renderer (if CMake available)
if command -v cmake &> /dev/null; then
    echo ""
    echo "=== Building C++ Renderer ==="
    cd "$PROJECT_DIR/renderer"
    mkdir -p build
    cd build
    cmake ..
    cmake --build .
    echo "C++ renderer built successfully"
else
    echo "CMake not found, skipping C++ renderer build"
fi

# Build Rust core
if command -v cargo &> /dev/null; then
    echo ""
    echo "=== Building Rust Core ==="
    cd "$PROJECT_DIR"
    cargo build --workspace
    echo "Rust core built successfully"
else
    echo "Cargo not found, skipping Rust build"
    echo "Install Rust: curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh"
fi

echo ""
echo "=== Build Complete ==="
