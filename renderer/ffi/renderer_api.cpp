/**
 * VibeViewer Renderer FFI Implementation
 *
 * Bridges C FFI API to the GrenzwertRenderer C++ wrapper.
 */

#include "renderer_api.h"
#include "grenzwert_wrapper.hpp"
#include <cstring>
#include <string>
#include <memory>
#include <vector>

using namespace vibeviewer;

/* Thread-local error message storage */
static thread_local std::string g_last_error;

static void set_error(const char* msg) {
    g_last_error = msg ? msg : "";
}

/* Opaque type implementations */
struct VVRenderer {
    std::unique_ptr<GrenzwertRenderer> renderer;
    uint32_t width;
    uint32_t height;
};

struct VVVolume {
    VVVolumeDesc desc;
    std::unique_ptr<uint8_t[]> data;
    uint64_t data_size;
    bool loaded_to_gpu;
};

struct VVViewport {
    VVRenderer* renderer;
    VVVolume* volume;
    VVRenderMode mode;
    uint32_t slice_index;
    VVWindowLevel window_level;
    VVCamera camera;
    std::vector<VVTransferPoint> transfer_points;
};

/* ============================================================================
 * Renderer Lifecycle
 * ============================================================================ */

VVResult vv_renderer_create(void* window_handle, VVRenderer** out_renderer) {
    if (!out_renderer) {
        set_error("Invalid output pointer");
        return VV_ERROR_INVALID_ARGUMENT;
    }

    auto vv_renderer = new VVRenderer();
    vv_renderer->renderer = std::make_unique<GrenzwertRenderer>();
    vv_renderer->width = 0;
    vv_renderer->height = 0;

    // Don't initialize yet - wait for first resize with valid dimensions
    *out_renderer = vv_renderer;
    return VV_SUCCESS;
}

void vv_renderer_destroy(VVRenderer* renderer) {
    if (renderer) {
        if (renderer->renderer) {
            renderer->renderer->Shutdown();
        }
        delete renderer;
    }
}

VVResult vv_renderer_resize(VVRenderer* renderer, uint32_t width, uint32_t height) {
    if (!renderer) {
        set_error("Invalid renderer");
        return VV_ERROR_INVALID_ARGUMENT;
    }

    if (width == 0 || height == 0) {
        return VV_SUCCESS; // Ignore zero-size resize
    }

    renderer->width = width;
    renderer->height = height;

    if (renderer->renderer) {
        if (!renderer->renderer->IsInitialized()) {
            // Lazy initialization on first valid resize
            // Note: window_handle was passed in create, we need to store it
            // For now, skip actual GPU init until we have proper window handling
        } else {
            renderer->renderer->Resize(width, height);
        }
    }

    return VV_SUCCESS;
}

VVResult vv_renderer_present(VVRenderer* renderer) {
    if (!renderer) {
        set_error("Invalid renderer");
        return VV_ERROR_INVALID_ARGUMENT;
    }

    if (renderer->renderer && renderer->renderer->IsInitialized()) {
        renderer->renderer->Present();
    }

    return VV_SUCCESS;
}

/* ============================================================================
 * Volume Management
 * ============================================================================ */

VVResult vv_volume_create(
    VVRenderer* renderer,
    const VVVolumeDesc* desc,
    const void* data,
    uint64_t data_size,
    VVVolume** out_volume
) {
    if (!renderer || !desc || !data || !out_volume) {
        set_error("Invalid argument");
        return VV_ERROR_INVALID_ARGUMENT;
    }

    auto volume = new VVVolume();
    volume->desc = *desc;
    volume->data_size = data_size;
    volume->data = std::make_unique<uint8_t[]>(data_size);
    std::memcpy(volume->data.get(), data, data_size);
    volume->loaded_to_gpu = false;

    // Upload to GPU if renderer is ready
    if (renderer->renderer && renderer->renderer->IsInitialized()) {
        VolumeDesc vd;
        vd.width = desc->width;
        vd.height = desc->height;
        vd.depth = desc->depth;

        switch (desc->format) {
            case VV_PIXEL_FORMAT_R8_UNORM:  vd.bits_per_voxel = 8; break;
            case VV_PIXEL_FORMAT_R16_UNORM: vd.bits_per_voxel = 16; break;
            case VV_PIXEL_FORMAT_R16_FLOAT: vd.bits_per_voxel = 16; break;
            case VV_PIXEL_FORMAT_R32_FLOAT: vd.bits_per_voxel = 32; break;
            default: vd.bits_per_voxel = 16;
        }

        vd.spacing[0] = desc->spacing_x;
        vd.spacing[1] = desc->spacing_y;
        vd.spacing[2] = desc->spacing_z;
        vd.rescale_slope = 1.0f;
        vd.rescale_intercept = 0.0f;

        if (renderer->renderer->LoadVolume(vd, volume->data.get(), data_size)) {
            volume->loaded_to_gpu = true;
        }
    }

    *out_volume = volume;
    return VV_SUCCESS;
}

void vv_volume_destroy(VVVolume* volume) {
    if (volume) {
        delete volume;
    }
}

/* ============================================================================
 * Viewport Management
 * ============================================================================ */

VVResult vv_viewport_create(VVRenderer* renderer, VVViewport** out_viewport) {
    if (!renderer || !out_viewport) {
        set_error("Invalid argument");
        return VV_ERROR_INVALID_ARGUMENT;
    }

    auto viewport = new VVViewport();
    viewport->renderer = renderer;
    viewport->volume = nullptr;
    viewport->mode = VV_RENDER_MODE_VOLUME_PATH;
    viewport->slice_index = 0;
    viewport->window_level = {40.0f, 400.0f};

    // Default camera
    viewport->camera.position[0] = 0.0f;
    viewport->camera.position[1] = 0.0f;
    viewport->camera.position[2] = 2.0f;
    viewport->camera.target[0] = 0.0f;
    viewport->camera.target[1] = 0.0f;
    viewport->camera.target[2] = 0.0f;
    viewport->camera.up[0] = 0.0f;
    viewport->camera.up[1] = 1.0f;
    viewport->camera.up[2] = 0.0f;
    viewport->camera.fov_degrees = 60.0f;
    viewport->camera.near_plane = 0.1f;
    viewport->camera.far_plane = 100.0f;

    *out_viewport = viewport;
    return VV_SUCCESS;
}

void vv_viewport_destroy(VVViewport* viewport) {
    if (viewport) {
        delete viewport;
    }
}

VVResult vv_viewport_bind_volume(VVViewport* viewport, VVVolume* volume) {
    if (!viewport) {
        set_error("Invalid viewport");
        return VV_ERROR_INVALID_ARGUMENT;
    }

    viewport->volume = volume;
    viewport->slice_index = 0;
    return VV_SUCCESS;
}

VVResult vv_viewport_set_render_mode(VVViewport* viewport, VVRenderMode mode) {
    if (!viewport) {
        set_error("Invalid viewport");
        return VV_ERROR_INVALID_ARGUMENT;
    }

    viewport->mode = mode;
    return VV_SUCCESS;
}

VVResult vv_viewport_set_slice(VVViewport* viewport, uint32_t slice_index) {
    if (!viewport) {
        set_error("Invalid viewport");
        return VV_ERROR_INVALID_ARGUMENT;
    }

    if (viewport->volume && slice_index >= viewport->volume->desc.depth) {
        set_error("Slice index out of range");
        return VV_ERROR_INVALID_ARGUMENT;
    }

    viewport->slice_index = slice_index;
    return VV_SUCCESS;
}

VVResult vv_viewport_set_window_level(VVViewport* viewport, VVWindowLevel wl) {
    if (!viewport) {
        set_error("Invalid viewport");
        return VV_ERROR_INVALID_ARGUMENT;
    }

    viewport->window_level = wl;

    if (viewport->renderer && viewport->renderer->renderer) {
        viewport->renderer->renderer->SetWindowLevel(wl.center, wl.width);
    }

    return VV_SUCCESS;
}

VVResult vv_viewport_set_camera(VVViewport* viewport, const VVCamera* camera) {
    if (!viewport || !camera) {
        set_error("Invalid argument");
        return VV_ERROR_INVALID_ARGUMENT;
    }

    viewport->camera = *camera;

    // Convert VVCamera to OrbitCamera
    if (viewport->renderer && viewport->renderer->renderer) {
        OrbitCamera orbit;

        // Calculate yaw/pitch/distance from position and target
        float dx = camera->position[0] - camera->target[0];
        float dy = camera->position[1] - camera->target[1];
        float dz = camera->position[2] - camera->target[2];

        orbit.distance = std::sqrt(dx*dx + dy*dy + dz*dz);
        orbit.yaw = std::atan2(dx, dz);
        orbit.pitch = std::asin(dy / orbit.distance);
        orbit.target[0] = camera->target[0];
        orbit.target[1] = camera->target[1];
        orbit.target[2] = camera->target[2];

        viewport->renderer->renderer->SetCamera(orbit);
    }

    return VV_SUCCESS;
}

VVResult vv_viewport_set_transfer_function(
    VVViewport* viewport,
    const VVTransferPoint* points,
    uint32_t num_points
) {
    if (!viewport || (!points && num_points > 0)) {
        set_error("Invalid argument");
        return VV_ERROR_INVALID_ARGUMENT;
    }

    viewport->transfer_points.clear();
    for (uint32_t i = 0; i < num_points; i++) {
        viewport->transfer_points.push_back(points[i]);
    }

    // Convert to GrenzwertRenderer format
    if (viewport->renderer && viewport->renderer->renderer) {
        std::vector<TransferNode> nodes;
        for (const auto& pt : viewport->transfer_points) {
            TransferNode node;
            node.intensity = pt.intensity;
            node.diffuse[0] = pt.r;
            node.diffuse[1] = pt.g;
            node.diffuse[2] = pt.b;
            node.specular[0] = 0.04f;
            node.specular[1] = 0.04f;
            node.specular[2] = 0.04f;
            node.roughness = 0.5f;
            node.opacity = pt.a;
            nodes.push_back(node);
        }
        viewport->renderer->renderer->SetTransferFunction(nodes);
    }

    return VV_SUCCESS;
}

VVResult vv_viewport_render(
    VVViewport* viewport,
    uint32_t x,
    uint32_t y,
    uint32_t width,
    uint32_t height
) {
    if (!viewport) {
        set_error("Invalid viewport");
        return VV_ERROR_INVALID_ARGUMENT;
    }

    if (!viewport->volume) {
        set_error("No volume bound");
        return VV_ERROR_INVALID_ARGUMENT;
    }

    if (viewport->renderer && viewport->renderer->renderer &&
        viewport->renderer->renderer->IsInitialized()) {

        RenderConfig config;
        config.width = width;
        config.height = height;
        config.enable_accumulation = true;
        config.max_bounces = 4;
        config.enable_auto_exposure = true;
        config.manual_exposure = 1.0f;
        config.enable_macro_grid = true;

        viewport->renderer->renderer->Render(config);
    }

    return VV_SUCCESS;
}

VVResult vv_viewport_read_pixels(
    VVViewport* viewport,
    void* buffer,
    uint32_t width,
    uint32_t height
) {
    if (!viewport || !buffer) {
        set_error("Invalid argument");
        return VV_ERROR_INVALID_ARGUMENT;
    }

    if (!viewport->renderer || !viewport->renderer->renderer) {
        set_error("Renderer not initialized");
        return VV_ERROR_NOT_INITIALIZED;
    }

    // Ensure volume is loaded to GPU if not already
    if (viewport->volume && !viewport->volume->loaded_to_gpu) {
        VolumeDesc vd;
        vd.width = viewport->volume->desc.width;
        vd.height = viewport->volume->desc.height;
        vd.depth = viewport->volume->desc.depth;

        switch (viewport->volume->desc.format) {
            case VV_PIXEL_FORMAT_R8_UNORM:  vd.bits_per_voxel = 8; break;
            case VV_PIXEL_FORMAT_R16_UNORM: vd.bits_per_voxel = 16; break;
            case VV_PIXEL_FORMAT_R16_FLOAT: vd.bits_per_voxel = 16; break;
            case VV_PIXEL_FORMAT_R32_FLOAT: vd.bits_per_voxel = 32; break;
            default: vd.bits_per_voxel = 16;
        }

        vd.spacing[0] = viewport->volume->desc.spacing_x;
        vd.spacing[1] = viewport->volume->desc.spacing_y;
        vd.spacing[2] = viewport->volume->desc.spacing_z;
        vd.rescale_slope = 1.0f;
        vd.rescale_intercept = 0.0f;

        // Initialize renderer if needed
        if (!viewport->renderer->renderer->IsInitialized()) {
            viewport->renderer->renderer->Initialize(nullptr, width, height);
        }

        if (viewport->renderer->renderer->LoadVolume(vd, viewport->volume->data.get(), viewport->volume->data_size)) {
            viewport->volume->loaded_to_gpu = true;
        }
    }

    // Render and read pixels
    RenderConfig config;
    config.width = width;
    config.height = height;
    config.enable_accumulation = true;
    config.max_bounces = 4;
    config.enable_auto_exposure = true;
    config.manual_exposure = 1.0f;
    config.enable_macro_grid = true;

    viewport->renderer->renderer->Render(config);

    if (!viewport->renderer->renderer->ReadPixels(buffer, width, height)) {
        set_error("Failed to read pixels");
        return VV_ERROR_GPU_ERROR;
    }

    return VV_SUCCESS;
}

/* ============================================================================
 * Utility Functions
 * ============================================================================ */

const char* vv_get_last_error(void) {
    return g_last_error.empty() ? nullptr : g_last_error.c_str();
}

const char* vv_get_version(void) {
#ifdef DILIGENT_ENABLED
    return "0.1.0-grenzwert";
#else
    return "0.1.0-stub";
#endif
}
