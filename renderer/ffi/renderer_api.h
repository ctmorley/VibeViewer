/**
 * VibeViewer Renderer FFI API
 *
 * C interface for the GPU renderer, designed for Rust interop.
 * Uses opaque pointers and C-compatible types.
 */

#ifndef VIBEVIEWER_RENDERER_API_H
#define VIBEVIEWER_RENDERER_API_H

#include <stdint.h>
#include <stdbool.h>

#ifdef __cplusplus
extern "C" {
#endif

/* Export macros */
#if defined(_WIN32) || defined(__CYGWIN__)
    #ifdef VIBEVIEWER_RENDERER_EXPORTS
        #define VV_API __declspec(dllexport)
    #else
        #define VV_API __declspec(dllimport)
    #endif
#else
    #define VV_API __attribute__((visibility("default")))
#endif

/* Opaque types */
typedef struct VVRenderer VVRenderer;
typedef struct VVViewport VVViewport;
typedef struct VVVolume VVVolume;

/* Error codes */
typedef enum VVResult {
    VV_SUCCESS = 0,
    VV_ERROR_INVALID_ARGUMENT = 1,
    VV_ERROR_OUT_OF_MEMORY = 2,
    VV_ERROR_GPU_ERROR = 3,
    VV_ERROR_NOT_INITIALIZED = 4,
    VV_ERROR_UNSUPPORTED = 5,
} VVResult;

/* Pixel format */
typedef enum VVPixelFormat {
    VV_PIXEL_FORMAT_R8_UNORM = 0,
    VV_PIXEL_FORMAT_R16_UNORM = 1,
    VV_PIXEL_FORMAT_R16_FLOAT = 2,
    VV_PIXEL_FORMAT_R32_FLOAT = 3,
} VVPixelFormat;

/* Render mode */
typedef enum VVRenderMode {
    VV_RENDER_MODE_SLICE_2D = 0,      /* 2D slice view with window/level */
    VV_RENDER_MODE_MIP = 1,            /* Maximum Intensity Projection */
    VV_RENDER_MODE_VOLUME_PATH = 2,    /* Path-traced volume rendering */
} VVRenderMode;

/* Volume descriptor */
typedef struct VVVolumeDesc {
    uint32_t width;
    uint32_t height;
    uint32_t depth;
    VVPixelFormat format;
    float spacing_x;
    float spacing_y;
    float spacing_z;
} VVVolumeDesc;

/* Window/level parameters */
typedef struct VVWindowLevel {
    float center;
    float width;
} VVWindowLevel;

/* Camera parameters (for 3D rendering) */
typedef struct VVCamera {
    float position[3];
    float target[3];
    float up[3];
    float fov_degrees;
    float near_plane;
    float far_plane;
} VVCamera;

/* Transfer function point */
typedef struct VVTransferPoint {
    float intensity;   /* 0.0 - 1.0 normalized intensity */
    float r, g, b, a;  /* RGBA color and opacity */
} VVTransferPoint;

/* ============================================================================
 * Renderer Lifecycle
 * ============================================================================ */

/**
 * Create a new renderer instance.
 *
 * @param window_handle Platform-specific window handle:
 *   - Windows: HWND
 *   - macOS: CAMetalLayer*
 *   - Linux: X11 Window or Wayland surface
 * @param out_renderer Output pointer to created renderer
 * @return VV_SUCCESS on success
 */
VV_API VVResult vv_renderer_create(void* window_handle, VVRenderer** out_renderer);

/**
 * Destroy a renderer instance and release all resources.
 */
VV_API void vv_renderer_destroy(VVRenderer* renderer);

/**
 * Resize the renderer's output surface.
 */
VV_API VVResult vv_renderer_resize(VVRenderer* renderer, uint32_t width, uint32_t height);

/**
 * Present the current frame to the window.
 */
VV_API VVResult vv_renderer_present(VVRenderer* renderer);

/* ============================================================================
 * Volume Management
 * ============================================================================ */

/**
 * Create a volume from raw pixel data.
 *
 * @param renderer The renderer instance
 * @param desc Volume descriptor with dimensions and format
 * @param data Raw pixel data (row-major, slice-major order)
 * @param data_size Size of data in bytes
 * @param out_volume Output pointer to created volume
 */
VV_API VVResult vv_volume_create(
    VVRenderer* renderer,
    const VVVolumeDesc* desc,
    const void* data,
    uint64_t data_size,
    VVVolume** out_volume
);

/**
 * Destroy a volume and release GPU resources.
 */
VV_API void vv_volume_destroy(VVVolume* volume);

/* ============================================================================
 * Viewport Management
 * ============================================================================ */

/**
 * Create a new viewport.
 *
 * @param renderer The renderer instance
 * @param out_viewport Output pointer to created viewport
 */
VV_API VVResult vv_viewport_create(VVRenderer* renderer, VVViewport** out_viewport);

/**
 * Destroy a viewport.
 */
VV_API void vv_viewport_destroy(VVViewport* viewport);

/**
 * Bind a volume to a viewport.
 */
VV_API VVResult vv_viewport_bind_volume(VVViewport* viewport, VVVolume* volume);

/**
 * Set the render mode for a viewport.
 */
VV_API VVResult vv_viewport_set_render_mode(VVViewport* viewport, VVRenderMode mode);

/**
 * Set the current slice index (for 2D mode).
 */
VV_API VVResult vv_viewport_set_slice(VVViewport* viewport, uint32_t slice_index);

/**
 * Set window/level parameters.
 */
VV_API VVResult vv_viewport_set_window_level(VVViewport* viewport, VVWindowLevel wl);

/**
 * Set camera parameters (for 3D mode).
 */
VV_API VVResult vv_viewport_set_camera(VVViewport* viewport, const VVCamera* camera);

/**
 * Set transfer function (for volume rendering).
 *
 * @param viewport The viewport
 * @param points Array of transfer function control points
 * @param num_points Number of control points
 */
VV_API VVResult vv_viewport_set_transfer_function(
    VVViewport* viewport,
    const VVTransferPoint* points,
    uint32_t num_points
);

/**
 * Render the viewport to its target region.
 *
 * @param viewport The viewport to render
 * @param x X position in window
 * @param y Y position in window
 * @param width Width of viewport region
 * @param height Height of viewport region
 */
VV_API VVResult vv_viewport_render(
    VVViewport* viewport,
    uint32_t x,
    uint32_t y,
    uint32_t width,
    uint32_t height
);

/**
 * Read rendered pixels to a CPU buffer.
 *
 * @param viewport The viewport to read from
 * @param buffer Output buffer (must be width * height * 4 bytes for RGBA)
 * @param width Width of the rendered region
 * @param height Height of the rendered region
 */
VV_API VVResult vv_viewport_read_pixels(
    VVViewport* viewport,
    void* buffer,
    uint32_t width,
    uint32_t height
);

/* ============================================================================
 * Utility Functions
 * ============================================================================ */

/**
 * Get the last error message.
 *
 * @return Null-terminated error string, or NULL if no error
 */
VV_API const char* vv_get_last_error(void);

/**
 * Get renderer version string.
 */
VV_API const char* vv_get_version(void);

#ifdef __cplusplus
}
#endif

#endif /* VIBEVIEWER_RENDERER_API_H */
