//! FFI bridge to the native C++ renderer
//!
//! Provides safe Rust wrappers around the C FFI functions defined in renderer_api.h

#![allow(dead_code)] // Allow unused during initial development

use std::ffi::{c_void, CStr};
use std::ptr;

/// Result codes from the native renderer
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VVResult {
    Success = 0,
    InvalidArgument = 1,
    OutOfMemory = 2,
    GpuError = 3,
    NotInitialized = 4,
    Unsupported = 5,
}

/// Pixel format for volume data
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VVPixelFormat {
    R8Unorm = 0,
    R16Unorm = 1,
    R16Float = 2,
    R32Float = 3,
}

/// Render mode
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VVRenderMode {
    Slice2D = 0,
    Mip = 1,
    VolumePath = 2,
}

/// Volume descriptor
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct VVVolumeDesc {
    pub width: u32,
    pub height: u32,
    pub depth: u32,
    pub format: VVPixelFormat,
    pub spacing_x: f32,
    pub spacing_y: f32,
    pub spacing_z: f32,
}

/// Window/level parameters
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct VVWindowLevel {
    pub center: f32,
    pub width: f32,
}

/// Camera parameters
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct VVCamera {
    pub position: [f32; 3],
    pub target: [f32; 3],
    pub up: [f32; 3],
    pub fov_degrees: f32,
    pub near_plane: f32,
    pub far_plane: f32,
}

/// Transfer function control point
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct VVTransferPoint {
    pub intensity: f32,
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

/// Opaque renderer handle
#[repr(C)]
pub struct VVRenderer {
    _private: [u8; 0],
}

/// Opaque volume handle
#[repr(C)]
pub struct VVVolume {
    _private: [u8; 0],
}

/// Opaque viewport handle
#[repr(C)]
pub struct VVViewport {
    _private: [u8; 0],
}

// FFI function declarations
// These would be linked from the C++ library
#[cfg(feature = "native-renderer")]
extern "C" {
    pub fn vv_renderer_create(
        window_handle: *mut c_void,
        out_renderer: *mut *mut VVRenderer,
    ) -> VVResult;

    pub fn vv_renderer_destroy(renderer: *mut VVRenderer);

    pub fn vv_renderer_resize(
        renderer: *mut VVRenderer,
        width: u32,
        height: u32,
    ) -> VVResult;

    pub fn vv_renderer_present(renderer: *mut VVRenderer) -> VVResult;

    pub fn vv_volume_create(
        renderer: *mut VVRenderer,
        desc: *const VVVolumeDesc,
        data: *const c_void,
        data_size: u64,
        out_volume: *mut *mut VVVolume,
    ) -> VVResult;

    pub fn vv_volume_destroy(volume: *mut VVVolume);

    pub fn vv_viewport_create(
        renderer: *mut VVRenderer,
        out_viewport: *mut *mut VVViewport,
    ) -> VVResult;

    pub fn vv_viewport_destroy(viewport: *mut VVViewport);

    pub fn vv_viewport_bind_volume(
        viewport: *mut VVViewport,
        volume: *mut VVVolume,
    ) -> VVResult;

    pub fn vv_viewport_set_render_mode(
        viewport: *mut VVViewport,
        mode: VVRenderMode,
    ) -> VVResult;

    pub fn vv_viewport_set_slice(
        viewport: *mut VVViewport,
        slice_index: u32,
    ) -> VVResult;

    pub fn vv_viewport_set_window_level(
        viewport: *mut VVViewport,
        wl: VVWindowLevel,
    ) -> VVResult;

    pub fn vv_viewport_set_camera(
        viewport: *mut VVViewport,
        camera: *const VVCamera,
    ) -> VVResult;

    pub fn vv_viewport_set_transfer_function(
        viewport: *mut VVViewport,
        points: *const VVTransferPoint,
        num_points: u32,
    ) -> VVResult;

    pub fn vv_viewport_render(
        viewport: *mut VVViewport,
        x: u32,
        y: u32,
        width: u32,
        height: u32,
    ) -> VVResult;

    pub fn vv_viewport_read_pixels(
        viewport: *mut VVViewport,
        buffer: *mut c_void,
        width: u32,
        height: u32,
    ) -> VVResult;

    pub fn vv_get_last_error() -> *const std::ffi::c_char;

    pub fn vv_get_version() -> *const std::ffi::c_char;
}

/// Safe wrapper for renderer operations
pub struct Renderer {
    ptr: *mut VVRenderer,
}

impl Renderer {
    /// Create a new renderer
    #[cfg(feature = "native-renderer")]
    pub fn new(window_handle: *mut c_void) -> Result<Self, String> {
        let mut renderer_ptr: *mut VVRenderer = ptr::null_mut();
        let result = unsafe { vv_renderer_create(window_handle, &mut renderer_ptr) };

        if result != VVResult::Success {
            return Err(Self::get_last_error());
        }

        Ok(Self { ptr: renderer_ptr })
    }

    /// Stub implementation when native renderer is not available
    #[cfg(not(feature = "native-renderer"))]
    pub fn new(_window_handle: *mut c_void) -> Result<Self, String> {
        Err("Native renderer not available. Build with 'native-renderer' feature.".to_string())
    }

    #[cfg(feature = "native-renderer")]
    fn get_last_error() -> String {
        unsafe {
            let err = vv_get_last_error();
            if err.is_null() {
                "Unknown error".to_string()
            } else {
                CStr::from_ptr(err).to_string_lossy().to_string()
            }
        }
    }

    #[cfg(not(feature = "native-renderer"))]
    fn get_last_error() -> String {
        "Native renderer not available".to_string()
    }
}

#[cfg(feature = "native-renderer")]
impl Drop for Renderer {
    fn drop(&mut self) {
        if !self.ptr.is_null() {
            unsafe { vv_renderer_destroy(self.ptr) };
        }
    }
}

impl Renderer {
    /// Get raw pointer for creating volumes/viewports
    #[cfg(feature = "native-renderer")]
    pub fn as_ptr(&self) -> *mut VVRenderer {
        self.ptr
    }

    #[cfg(not(feature = "native-renderer"))]
    pub fn as_ptr(&self) -> *mut VVRenderer {
        ptr::null_mut()
    }

    /// Resize the renderer
    #[cfg(feature = "native-renderer")]
    pub fn resize(&mut self, width: u32, height: u32) -> Result<(), String> {
        let result = unsafe { vv_renderer_resize(self.ptr, width, height) };
        if result != VVResult::Success {
            Err(Self::get_last_error())
        } else {
            Ok(())
        }
    }

    #[cfg(not(feature = "native-renderer"))]
    pub fn resize(&mut self, _width: u32, _height: u32) -> Result<(), String> {
        Err("Native renderer not available".to_string())
    }
}

/// Safe wrapper for volume data
pub struct Volume {
    ptr: *mut VVVolume,
}

impl Volume {
    /// Create a new volume from raw data
    #[cfg(feature = "native-renderer")]
    pub fn new(
        renderer: &Renderer,
        desc: &VVVolumeDesc,
        data: &[u8],
    ) -> Result<Self, String> {
        let mut volume_ptr: *mut VVVolume = ptr::null_mut();
        let result = unsafe {
            vv_volume_create(
                renderer.as_ptr(),
                desc,
                data.as_ptr() as *const c_void,
                data.len() as u64,
                &mut volume_ptr,
            )
        };

        if result != VVResult::Success {
            return Err(Renderer::get_last_error());
        }

        Ok(Self { ptr: volume_ptr })
    }

    #[cfg(not(feature = "native-renderer"))]
    pub fn new(
        _renderer: &Renderer,
        _desc: &VVVolumeDesc,
        _data: &[u8],
    ) -> Result<Self, String> {
        Err("Native renderer not available".to_string())
    }

    /// Get raw pointer
    pub fn as_ptr(&self) -> *mut VVVolume {
        self.ptr
    }
}

#[cfg(feature = "native-renderer")]
impl Drop for Volume {
    fn drop(&mut self) {
        if !self.ptr.is_null() {
            unsafe { vv_volume_destroy(self.ptr) };
        }
    }
}

/// Safe wrapper for viewport
pub struct Viewport {
    ptr: *mut VVViewport,
}

impl Viewport {
    /// Create a new viewport
    #[cfg(feature = "native-renderer")]
    pub fn new(renderer: &Renderer) -> Result<Self, String> {
        let mut viewport_ptr: *mut VVViewport = ptr::null_mut();
        let result = unsafe { vv_viewport_create(renderer.as_ptr(), &mut viewport_ptr) };

        if result != VVResult::Success {
            return Err(Renderer::get_last_error());
        }

        Ok(Self { ptr: viewport_ptr })
    }

    #[cfg(not(feature = "native-renderer"))]
    pub fn new(_renderer: &Renderer) -> Result<Self, String> {
        Err("Native renderer not available".to_string())
    }

    /// Bind a volume to this viewport
    #[cfg(feature = "native-renderer")]
    pub fn bind_volume(&mut self, volume: &Volume) -> Result<(), String> {
        let result = unsafe { vv_viewport_bind_volume(self.ptr, volume.as_ptr()) };
        if result != VVResult::Success {
            Err(Renderer::get_last_error())
        } else {
            Ok(())
        }
    }

    #[cfg(not(feature = "native-renderer"))]
    pub fn bind_volume(&mut self, _volume: &Volume) -> Result<(), String> {
        Err("Native renderer not available".to_string())
    }

    /// Set render mode
    #[cfg(feature = "native-renderer")]
    pub fn set_render_mode(&mut self, mode: VVRenderMode) -> Result<(), String> {
        let result = unsafe { vv_viewport_set_render_mode(self.ptr, mode) };
        if result != VVResult::Success {
            Err(Renderer::get_last_error())
        } else {
            Ok(())
        }
    }

    #[cfg(not(feature = "native-renderer"))]
    pub fn set_render_mode(&mut self, _mode: VVRenderMode) -> Result<(), String> {
        Err("Native renderer not available".to_string())
    }

    /// Set window/level
    #[cfg(feature = "native-renderer")]
    pub fn set_window_level(&mut self, center: f32, width: f32) -> Result<(), String> {
        let wl = VVWindowLevel { center, width };
        let result = unsafe { vv_viewport_set_window_level(self.ptr, wl) };
        if result != VVResult::Success {
            Err(Renderer::get_last_error())
        } else {
            Ok(())
        }
    }

    #[cfg(not(feature = "native-renderer"))]
    pub fn set_window_level(&mut self, _center: f32, _width: f32) -> Result<(), String> {
        Err("Native renderer not available".to_string())
    }

    /// Set camera
    #[cfg(feature = "native-renderer")]
    pub fn set_camera(&mut self, camera: &VVCamera) -> Result<(), String> {
        let result = unsafe { vv_viewport_set_camera(self.ptr, camera) };
        if result != VVResult::Success {
            Err(Renderer::get_last_error())
        } else {
            Ok(())
        }
    }

    #[cfg(not(feature = "native-renderer"))]
    pub fn set_camera(&mut self, _camera: &VVCamera) -> Result<(), String> {
        Err("Native renderer not available".to_string())
    }

    /// Set transfer function
    #[cfg(feature = "native-renderer")]
    pub fn set_transfer_function(&mut self, points: &[VVTransferPoint]) -> Result<(), String> {
        let result = unsafe {
            vv_viewport_set_transfer_function(self.ptr, points.as_ptr(), points.len() as u32)
        };
        if result != VVResult::Success {
            Err(Renderer::get_last_error())
        } else {
            Ok(())
        }
    }

    #[cfg(not(feature = "native-renderer"))]
    pub fn set_transfer_function(&mut self, _points: &[VVTransferPoint]) -> Result<(), String> {
        Err("Native renderer not available".to_string())
    }

    /// Render and read pixels to buffer (RGBA format)
    #[cfg(feature = "native-renderer")]
    pub fn render_to_buffer(&mut self, width: u32, height: u32) -> Result<Vec<u8>, String> {
        let buffer_size = (width * height * 4) as usize;
        let mut buffer = vec![0u8; buffer_size];

        let result = unsafe {
            vv_viewport_read_pixels(
                self.ptr,
                buffer.as_mut_ptr() as *mut c_void,
                width,
                height,
            )
        };

        if result != VVResult::Success {
            Err(Renderer::get_last_error())
        } else {
            Ok(buffer)
        }
    }

    #[cfg(not(feature = "native-renderer"))]
    pub fn render_to_buffer(&mut self, _width: u32, _height: u32) -> Result<Vec<u8>, String> {
        Err("Native renderer not available".to_string())
    }
}

#[cfg(feature = "native-renderer")]
impl Drop for Viewport {
    fn drop(&mut self) {
        if !self.ptr.is_null() {
            unsafe { vv_viewport_destroy(self.ptr) };
        }
    }
}

/// Get the renderer version string
#[cfg(feature = "native-renderer")]
pub fn get_version() -> String {
    unsafe {
        let version = vv_get_version();
        if version.is_null() {
            "unknown".to_string()
        } else {
            CStr::from_ptr(version).to_string_lossy().to_string()
        }
    }
}

#[cfg(not(feature = "native-renderer"))]
pub fn get_version() -> String {
    "stub (no native renderer)".to_string()
}
