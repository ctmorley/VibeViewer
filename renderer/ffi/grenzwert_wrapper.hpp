/**
 * Grenzwert Path Tracer Wrapper
 *
 * C++ wrapper class that isolates the Grenzwert renderer from the FFI layer.
 * This provides a clean interface for volume rendering without exposing
 * the full Diligent Engine API.
 */

#ifndef VIBEVIEWER_GRENZWERT_WRAPPER_HPP
#define VIBEVIEWER_GRENZWERT_WRAPPER_HPP

#include <memory>
#include <vector>
#include <cstdint>
#include <functional>

namespace vibeviewer {

// Forward declarations for Diligent types (avoid header pollution)
namespace diligent {
    struct IRenderDevice;
    struct IDeviceContext;
    struct ISwapChain;
    struct ITexture;
}

/**
 * Camera state for orbit-style control matching Grenzwert's OrbitCameraController
 */
struct OrbitCamera {
    float yaw = 0.0f;        // Rotation around Y axis (radians)
    float pitch = 0.0f;      // Rotation around X axis (radians)
    float distance = 2.0f;   // Distance from target
    float target[3] = {0.0f, 0.0f, 0.0f};  // Look-at target point

    // Smoothing parameters (matching Grenzwert)
    float smooth_rot = 10.0f;
    float smooth_zoom = 10.0f;
};

/**
 * Transfer function node for volume rendering
 */
struct TransferNode {
    float intensity;      // Normalized intensity [0, 1]
    float diffuse[3];     // RGB diffuse color
    float specular[3];    // RGB specular color
    float roughness;      // Surface roughness
    float opacity;        // Opacity value
};

/**
 * Volume data descriptor
 */
struct VolumeDesc {
    uint32_t width;
    uint32_t height;
    uint32_t depth;
    uint32_t bits_per_voxel;  // 8, 16, or 32
    float spacing[3];         // Physical spacing in mm
    float rescale_slope;
    float rescale_intercept;
};

/**
 * Render output configuration
 */
struct RenderConfig {
    uint32_t width;
    uint32_t height;
    bool enable_accumulation;     // Progressive refinement
    uint32_t max_bounces;         // Ray bounce depth
    bool enable_auto_exposure;
    float manual_exposure;
    bool enable_macro_grid;       // Acceleration structure
};

/**
 * GrenzwertRenderer - Wrapper around the GroundTruthPathTracer
 *
 * Provides a simplified interface for volume rendering with path tracing.
 */
class GrenzwertRenderer {
public:
    GrenzwertRenderer();
    ~GrenzwertRenderer();

    // Non-copyable
    GrenzwertRenderer(const GrenzwertRenderer&) = delete;
    GrenzwertRenderer& operator=(const GrenzwertRenderer&) = delete;

    /**
     * Initialize the renderer with a native window handle.
     *
     * @param window_handle Platform-specific window handle
     * @param width Initial width
     * @param height Initial height
     * @return true on success
     */
    bool Initialize(void* window_handle, uint32_t width, uint32_t height);

    /**
     * Shutdown and release all resources.
     */
    void Shutdown();

    /**
     * Resize the render target.
     */
    bool Resize(uint32_t width, uint32_t height);

    /**
     * Load volume data.
     *
     * @param desc Volume descriptor
     * @param data Raw voxel data (row-major, slice-major order)
     * @param data_size Size in bytes
     * @return true on success
     */
    bool LoadVolume(const VolumeDesc& desc, const void* data, size_t data_size);

    /**
     * Unload current volume.
     */
    void UnloadVolume();

    /**
     * Set camera state.
     */
    void SetCamera(const OrbitCamera& camera);

    /**
     * Get current camera state.
     */
    OrbitCamera GetCamera() const;

    /**
     * Set transfer function.
     */
    void SetTransferFunction(const std::vector<TransferNode>& nodes);

    /**
     * Set window/level for slice rendering.
     */
    void SetWindowLevel(float center, float width);

    /**
     * Set AABB crop region (normalized 0-1 coordinates).
     */
    void SetCropRegion(float min[3], float max[3]);

    /**
     * Render a frame.
     *
     * @param config Render configuration
     * @return Frame number (for accumulation tracking)
     */
    uint32_t Render(const RenderConfig& config);

    /**
     * Present the rendered frame to the window.
     */
    void Present();

    /**
     * Read back rendered pixels to CPU buffer.
     *
     * @param buffer Output buffer (must be width * height * 4 bytes for RGBA)
     * @param width Output width
     * @param height Output height
     * @return true on success
     */
    bool ReadPixels(void* buffer, uint32_t width, uint32_t height);

    /**
     * Get current frame number (for progressive rendering).
     */
    uint32_t GetFrameNumber() const;

    /**
     * Reset frame accumulation (call when camera/TF changes).
     */
    void ResetAccumulation();

    /**
     * Check if renderer is initialized.
     */
    bool IsInitialized() const { return m_initialized; }

    /**
     * Get last error message.
     */
    const char* GetLastError() const { return m_last_error.c_str(); }

private:
    struct Impl;
    std::unique_ptr<Impl> m_impl;
    bool m_initialized = false;
    std::string m_last_error;

    void SetError(const char* msg);
};

} // namespace vibeviewer

#endif // VIBEVIEWER_GRENZWERT_WRAPPER_HPP
