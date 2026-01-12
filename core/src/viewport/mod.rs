//! Viewport management and 2D/3D slice rendering
//!
//! Handles viewport state, slice navigation, window/level, MPR, and GPU/CPU-based rendering.
//! When the `native-renderer` feature is enabled, uses the Grenzwert path tracer via FFI.
//! Otherwise, falls back to CPU-based ray casting.

use std::collections::HashMap;
use std::io::Cursor;

use dicom_object::open_file;
use dicom_pixeldata::PixelDecoder;
use image::{GrayImage, ImageEncoder, RgbaImage, Rgba};
use uuid::Uuid;

use crate::dicom::SeriesData;
use crate::gpu;
use crate::{Error, Result};

#[cfg(feature = "native-renderer")]
use crate::bridge::{
    Renderer as NativeRenderer,
    Volume as NativeVolume,
    Viewport as NativeViewport,
    VVVolumeDesc, VVPixelFormat, VVRenderMode, VVCamera, VVTransferPoint,
};

/// MPR plane types
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MprPlane {
    Axial,
    Sagittal,
    Coronal,
}

/// Camera state for 3D volume rendering
#[derive(Debug, Clone)]
pub struct Camera3D {
    pub yaw: f64,
    pub pitch: f64,
    pub distance: f64,
    pub target: [f64; 3],
}

impl Default for Camera3D {
    fn default() -> Self {
        Self {
            yaw: 0.0,
            pitch: 0.0,
            distance: 2.0,
            target: [0.0, 0.0, 0.0],
        }
    }
}

/// Transfer function node for volume rendering
#[derive(Debug, Clone)]
pub struct TransferFunctionNode {
    pub intensity: f64,
    pub color: [u8; 3],
    pub opacity: f64,
}

/// Volume data loaded from a DICOM series
#[derive(Debug, Clone)]
pub struct VolumeData {
    pub data: Vec<i32>,
    pub width: u32,
    pub height: u32,
    pub depth: u32,
    pub spacing: [f64; 3],
}

/// Cached volume with pre-windowed slices for fast MPR rendering
#[derive(Debug)]
pub struct CachedVolume {
    /// Raw i32 volume data (HU values after rescale)
    pub raw_data: Vec<i32>,
    pub width: u32,
    pub height: u32,
    pub depth: u32,
    /// Pre-computed windowed slices (updated when window/level changes)
    pub windowed_slices: Vec<Vec<u8>>,
    pub cached_window_center: f64,
    pub cached_window_width: f64,
}

/// Manages all active viewports
#[derive(Debug, Default)]
pub struct ViewportManager {
    viewports: HashMap<Uuid, Viewport>,
}

/// Information about a bound series
#[derive(Debug, Clone)]
pub struct BoundSeries {
    pub study_id: Uuid,
    pub series_uid: String,
    pub data: SeriesData,
}

/// A single viewport instance
#[derive(Debug)]
pub struct Viewport {
    pub id: Uuid,
    pub purpose: Option<String>,
    pub bound_series: Option<BoundSeries>,
    pub slice_index: u32,
    pub slice_count: u32,
    pub window_center: f64,
    pub window_width: f64,
    pub image_width: u32,
    pub image_height: u32,
    // MPR state
    pub mpr_axial_index: u32,
    pub mpr_sagittal_index: u32,
    pub mpr_coronal_index: u32,
    // 3D camera state
    pub camera: Camera3D,
    // Volume data cache
    pub volume: Option<VolumeData>,
    // Cached volume data for fast rendering
    pub cached_volume: Option<CachedVolume>,
    // Transfer function for 3D rendering
    pub transfer_function: Vec<TransferFunctionNode>,
}

impl ViewportManager {
    pub fn new() -> Self {
        Self::default()
    }

    /// Create a new viewport
    pub fn create_viewport(&mut self, purpose: Option<String>) -> Uuid {
        let id = Uuid::new_v4();
        let viewport = Viewport {
            id,
            purpose,
            bound_series: None,
            slice_index: 0,
            slice_count: 0,
            window_center: 40.0,  // CT soft tissue default
            window_width: 400.0,
            image_width: 0,
            image_height: 0,
            mpr_axial_index: 0,
            mpr_sagittal_index: 0,
            mpr_coronal_index: 0,
            camera: Camera3D::default(),
            volume: None,
            cached_volume: None,
            transfer_function: Self::default_transfer_function(),
        };
        self.viewports.insert(id, viewport);
        id
    }

    /// Default transfer function for CT volume rendering
    fn default_transfer_function() -> Vec<TransferFunctionNode> {
        vec![
            TransferFunctionNode { intensity: -1024.0, color: [0, 0, 0], opacity: 0.0 },
            TransferFunctionNode { intensity: -500.0, color: [139, 90, 43], opacity: 0.0 },
            TransferFunctionNode { intensity: -100.0, color: [255, 200, 150], opacity: 0.1 },
            TransferFunctionNode { intensity: 0.0, color: [255, 220, 180], opacity: 0.3 },
            TransferFunctionNode { intensity: 300.0, color: [255, 255, 255], opacity: 0.8 },
            TransferFunctionNode { intensity: 1500.0, color: [255, 255, 255], opacity: 1.0 },
        ]
    }

    /// Bind a series to a viewport
    pub fn bind_series(
        &mut self,
        viewport_id: Uuid,
        study_id: Uuid,
        series_uid: String,
        data: SeriesData,
    ) -> Result<()> {
        let viewport = self.get_viewport_mut(viewport_id)?;

        let slice_count = data.instances.len() as u32;
        let image_width = data.columns;
        let image_height = data.rows;
        let window_center = data.default_window_center;
        let window_width = data.default_window_width;

        // Set MPR indices to middle of each dimension
        viewport.mpr_axial_index = slice_count / 2;
        viewport.mpr_sagittal_index = image_width / 2;
        viewport.mpr_coronal_index = image_height / 2;

        viewport.bound_series = Some(BoundSeries {
            study_id,
            series_uid,
            data,
        });
        viewport.slice_index = slice_count / 2;  // Start at middle
        viewport.slice_count = slice_count;
        viewport.image_width = image_width;
        viewport.image_height = image_height;
        viewport.window_center = window_center;
        viewport.window_width = window_width;
        viewport.volume = None;  // Will be loaded on demand
        viewport.cached_volume = None;  // Will be loaded on first render

        Ok(())
    }

    /// Set MPR slice index for a specific plane
    pub fn set_mpr_slice(&mut self, viewport_id: Uuid, plane: MprPlane, index: u32) -> Result<()> {
        let viewport = self.get_viewport_mut(viewport_id)?;

        if viewport.bound_series.is_none() {
            return Err(Error::ViewportNotBound);
        }

        match plane {
            MprPlane::Axial => {
                if index >= viewport.slice_count {
                    return Err(Error::InvalidSliceIndex { index, max: viewport.slice_count.saturating_sub(1) });
                }
                viewport.mpr_axial_index = index;
            }
            MprPlane::Sagittal => {
                if index >= viewport.image_width {
                    return Err(Error::InvalidSliceIndex { index, max: viewport.image_width.saturating_sub(1) });
                }
                viewport.mpr_sagittal_index = index;
            }
            MprPlane::Coronal => {
                if index >= viewport.image_height {
                    return Err(Error::InvalidSliceIndex { index, max: viewport.image_height.saturating_sub(1) });
                }
                viewport.mpr_coronal_index = index;
            }
        }
        Ok(())
    }

    /// Update camera state for 3D rendering
    pub fn set_camera(&mut self, viewport_id: Uuid, camera: Camera3D) -> Result<()> {
        let viewport = self.get_viewport_mut(viewport_id)?;
        viewport.camera = camera;
        Ok(())
    }

    /// Set transfer function for volume rendering
    pub fn set_transfer_function(&mut self, viewport_id: Uuid, tf: Vec<TransferFunctionNode>) -> Result<()> {
        let viewport = self.get_viewport_mut(viewport_id)?;
        viewport.transfer_function = tf;
        Ok(())
    }

    /// Set the current slice index
    pub fn set_slice(&mut self, viewport_id: Uuid, index: u32) -> Result<()> {
        let viewport = self.get_viewport_mut(viewport_id)?;

        if viewport.bound_series.is_none() {
            return Err(Error::ViewportNotBound);
        }

        if index >= viewport.slice_count {
            return Err(Error::InvalidSliceIndex {
                index,
                max: viewport.slice_count.saturating_sub(1),
            });
        }

        viewport.slice_index = index;
        Ok(())
    }

    /// Set window center and width
    pub fn set_window_level(
        &mut self,
        viewport_id: Uuid,
        center: f64,
        width: f64,
    ) -> Result<()> {
        let viewport = self.get_viewport_mut(viewport_id)?;
        viewport.window_center = center;
        viewport.window_width = width.max(1.0); // Prevent division by zero
        Ok(())
    }

    /// Get a viewport by ID
    pub fn get_viewport(&self, id: Uuid) -> Result<&Viewport> {
        self.viewports
            .get(&id)
            .ok_or_else(|| Error::ViewportNotFound(id.to_string()))
    }

    fn get_viewport_mut(&mut self, id: Uuid) -> Result<&mut Viewport> {
        self.viewports
            .get_mut(&id)
            .ok_or_else(|| Error::ViewportNotFound(id.to_string()))
    }

    /// Render the current viewport state to a PNG image
    pub fn render_to_png(&self, viewport_id: Uuid) -> Result<Vec<u8>> {
        let viewport = self.get_viewport(viewport_id)?;

        let bound = viewport
            .bound_series
            .as_ref()
            .ok_or(Error::ViewportNotBound)?;

        let instance_data = bound
            .data
            .instances
            .get(viewport.slice_index as usize)
            .ok_or_else(|| Error::InvalidSliceIndex {
                index: viewport.slice_index,
                max: viewport.slice_count.saturating_sub(1),
            })?;

        // Load pixel data from DICOM file
        let raw_pixels = Self::load_pixel_data(
            &instance_data.file_path,
            viewport.image_width,
            viewport.image_height,
            bound.data.bits_allocated,
        )?;

        // Apply rescale and window/level transform
        let output_pixels = Self::apply_window_level(
            &raw_pixels,
            instance_data.rescale_slope,
            instance_data.rescale_intercept,
            viewport.window_center,
            viewport.window_width,
        );

        // Create grayscale image and encode as PNG
        let image = GrayImage::from_raw(
            viewport.image_width,
            viewport.image_height,
            output_pixels,
        )
        .ok_or_else(|| Error::RenderFailed("Failed to create image buffer".to_string()))?;

        let mut png_data = Vec::new();
        let encoder = image::codecs::png::PngEncoder::new(Cursor::new(&mut png_data));
        encoder
            .write_image(
                image.as_raw(),
                viewport.image_width,
                viewport.image_height,
                image::ExtendedColorType::L8,
            )
            .map_err(|e| Error::RenderFailed(e.to_string()))?;

        Ok(png_data)
    }

    /// Load raw pixel data from a DICOM file
    fn load_pixel_data(
        file_path: &str,
        _width: u32,
        _height: u32,
        bits_allocated: u16,
    ) -> Result<Vec<i32>> {
        let obj = open_file(file_path).map_err(|e| Error::DicomParse(e.to_string()))?;

        // Use dicom-pixeldata to decode
        let pixel_data = obj
            .decode_pixel_data()
            .map_err(|e| Error::DicomParse(format!("Failed to decode pixel data: {}", e)))?;

        // Get raw bytes and convert based on bits allocated
        let data = pixel_data.data();

        let pixels: Vec<i32> = if bits_allocated <= 8 {
            data.iter().map(|&v| v as i32).collect()
        } else {
            // 16-bit data - interpret as little-endian u16
            data.chunks_exact(2)
                .map(|chunk| u16::from_le_bytes([chunk[0], chunk[1]]) as i32)
                .collect()
        };

        Ok(pixels)
    }

    /// Apply rescale slope/intercept and window/level transform
    fn apply_window_level(
        raw_pixels: &[i32],
        slope: f64,
        intercept: f64,
        window_center: f64,
        window_width: f64,
    ) -> Vec<u8> {
        let half_width = window_width / 2.0;
        let min_val = window_center - half_width;
        let max_val = window_center + half_width;
        let range = max_val - min_val;

        raw_pixels
            .iter()
            .map(|&raw| {
                // Apply rescale: HU = raw * slope + intercept
                let hu = (raw as f64) * slope + intercept;

                // Apply window/level transform
                let normalized = if hu <= min_val {
                    0.0
                } else if hu >= max_val {
                    1.0
                } else {
                    (hu - min_val) / range
                };

                // Convert to 8-bit
                (normalized * 255.0).round() as u8
            })
            .collect()
    }

    /// Ensure volume data is cached for fast MPR rendering (mutable version)
    pub fn ensure_volume_cached(&mut self, viewport_id: Uuid) -> Result<()> {
        let viewport = self.get_viewport(viewport_id)?;

        // Check if we need to rebuild the cache
        let needs_rebuild = match &viewport.cached_volume {
            None => true,
            Some(cache) => {
                cache.cached_window_center != viewport.window_center ||
                cache.cached_window_width != viewport.window_width
            }
        };

        if !needs_rebuild {
            return Ok(());
        }

        let viewport = self.get_viewport(viewport_id)?;
        let bound = viewport
            .bound_series
            .as_ref()
            .ok_or(Error::ViewportNotBound)?;

        let width = viewport.image_width;
        let height = viewport.image_height;
        let depth = viewport.slice_count;
        let window_center = viewport.window_center;
        let window_width = viewport.window_width;
        let bits_allocated = bound.data.bits_allocated;

        // Clone the instance data to avoid borrowing issues
        let instances: Vec<_> = bound.data.instances.iter().map(|inst| {
            (inst.file_path.clone(), inst.rescale_slope, inst.rescale_intercept)
        }).collect();

        tracing::info!("Loading and caching volume data: {}x{}x{} ({} slices)", width, height, depth, instances.len());

        // Load all slices
        let mut raw_data = Vec::with_capacity((width * height * depth) as usize);
        let mut windowed_slices = Vec::with_capacity(instances.len());

        for (file_path, slope, intercept) in &instances {
            let raw_pixels = Self::load_pixel_data(file_path, width, height, bits_allocated)?;

            // Apply rescale to get HU values
            let hu_pixels: Vec<i32> = raw_pixels.iter()
                .map(|&raw| (raw as f64 * slope + intercept) as i32)
                .collect();

            // Apply window/level for pre-rendered slices
            let windowed = Self::apply_window_level(&raw_pixels, *slope, *intercept, window_center, window_width);

            raw_data.extend(hu_pixels);
            windowed_slices.push(windowed);
        }

        let cached = CachedVolume {
            raw_data,
            width,
            height,
            depth,
            windowed_slices,
            cached_window_center: window_center,
            cached_window_width: window_width,
        };

        // Now update the viewport with the cached volume
        let viewport = self.get_viewport_mut(viewport_id)?;
        viewport.cached_volume = Some(cached);

        tracing::info!("Volume cached successfully");
        Ok(())
    }

    /// Render MPR (Multi-Planar Reconstruction) slice to PNG using cached volume
    pub fn render_mpr_to_png(&mut self, viewport_id: Uuid, plane: MprPlane) -> Result<Vec<u8>> {
        // For axial, just use the regular render (faster for single slice)
        if plane == MprPlane::Axial {
            return self.render_to_png(viewport_id);
        }

        // Ensure volume is cached
        self.ensure_volume_cached(viewport_id)?;

        let viewport = self.get_viewport(viewport_id)?;

        // Get cached volume
        let cached = viewport
            .cached_volume
            .as_ref()
            .ok_or_else(|| Error::RenderFailed("Volume not cached".to_string()))?;

        let (output_width, output_height, slice_index) = match plane {
            MprPlane::Axial => unreachable!(), // Handled above
            MprPlane::Sagittal => {
                // Sagittal = (z, y) at x
                (cached.depth, cached.height, viewport.mpr_sagittal_index)
            }
            MprPlane::Coronal => {
                // Coronal = (x, z) at y
                (cached.width, cached.depth, viewport.mpr_coronal_index)
            }
        };

        // Extract MPR plane from cached windowed slices
        let mut output_pixels = vec![0u8; (output_width * output_height) as usize];

        for slice_idx in 0..cached.depth as usize {
            let slice_pixels = &cached.windowed_slices[slice_idx];

            match plane {
                MprPlane::Axial => unreachable!(),
                MprPlane::Sagittal => {
                    // Extract column at x = slice_index from this slice
                    let x = slice_index as usize;
                    if x < cached.width as usize {
                        for y in 0..cached.height as usize {
                            let src_idx = y * cached.width as usize + x;
                            if src_idx < slice_pixels.len() {
                                // Output: z varies horizontally, y varies vertically
                                let dst_idx = y * output_width as usize + slice_idx;
                                if dst_idx < output_pixels.len() {
                                    output_pixels[dst_idx] = slice_pixels[src_idx];
                                }
                            }
                        }
                    }
                }
                MprPlane::Coronal => {
                    // Extract row at y = slice_index from this slice
                    let y = slice_index as usize;
                    if y < cached.height as usize {
                        for x in 0..cached.width as usize {
                            let src_idx = y * cached.width as usize + x;
                            if src_idx < slice_pixels.len() {
                                // Output: x varies horizontally, z varies vertically
                                let dst_idx = slice_idx * output_width as usize + x;
                                if dst_idx < output_pixels.len() {
                                    output_pixels[dst_idx] = slice_pixels[src_idx];
                                }
                            }
                        }
                    }
                }
            }
        }

        // Create grayscale image and encode as PNG
        let image = GrayImage::from_raw(output_width, output_height, output_pixels)
            .ok_or_else(|| Error::RenderFailed("Failed to create MPR image buffer".to_string()))?;

        let mut png_data = Vec::new();
        let encoder = image::codecs::png::PngEncoder::new(Cursor::new(&mut png_data));
        encoder
            .write_image(
                image.as_raw(),
                output_width,
                output_height,
                image::ExtendedColorType::L8,
            )
            .map_err(|e| Error::RenderFailed(e.to_string()))?;

        Ok(png_data)
    }

    /// Render 3D volume with ray casting (CPU fallback, simple MIP/composite)
    pub fn render_3d_to_png(&self, viewport_id: Uuid, width: u32, height: u32) -> Result<Vec<u8>> {
        let viewport = self.get_viewport(viewport_id)?;

        let bound = viewport
            .bound_series
            .as_ref()
            .ok_or(Error::ViewportNotBound)?;

        // Simple ray-cast volume rendering
        let cam = &viewport.camera;

        // Camera setup
        let cos_yaw = cam.yaw.cos() as f32;
        let sin_yaw = cam.yaw.sin() as f32;
        let cos_pitch = cam.pitch.cos() as f32;
        let sin_pitch = cam.pitch.sin() as f32;

        // Camera position (orbiting around target)
        let cam_x = cam.target[0] as f32 + cam.distance as f32 * cos_pitch * sin_yaw;
        let cam_y = cam.target[1] as f32 + cam.distance as f32 * sin_pitch;
        let cam_z = cam.target[2] as f32 + cam.distance as f32 * cos_pitch * cos_yaw;

        // Camera direction vectors
        let forward = [
            -cos_pitch * sin_yaw,
            -sin_pitch,
            -cos_pitch * cos_yaw,
        ];
        let right = [cos_yaw, 0.0f32, -sin_yaw];
        let up = [
            sin_pitch * sin_yaw,
            cos_pitch,
            sin_pitch * cos_yaw,
        ];

        // Volume bounds (normalized)
        let vol_w = viewport.image_width as f32;
        let vol_h = viewport.image_height as f32;
        let vol_d = viewport.slice_count as f32;
        let max_dim = vol_w.max(vol_h).max(vol_d);

        // Load all slices into volume (this is expensive, should be cached)
        let mut volume: Vec<Vec<u8>> = Vec::new();
        for instance_data in &bound.data.instances {
            let raw_pixels = Self::load_pixel_data(
                &instance_data.file_path,
                viewport.image_width,
                viewport.image_height,
                bound.data.bits_allocated,
            )?;
            let slice = Self::apply_window_level(
                &raw_pixels,
                instance_data.rescale_slope,
                instance_data.rescale_intercept,
                viewport.window_center,
                viewport.window_width,
            );
            volume.push(slice);
        }

        // Ray casting
        let mut output = vec![Rgba([0u8, 0u8, 0u8, 255u8]); (width * height) as usize];
        let fov = std::f32::consts::PI / 4.0;
        let aspect = width as f32 / height as f32;

        for py in 0..height {
            for px in 0..width {
                // Compute ray direction
                let ndc_x = (px as f32 + 0.5) / width as f32 * 2.0 - 1.0;
                let ndc_y = 1.0 - (py as f32 + 0.5) / height as f32 * 2.0;

                let ray_dir = [
                    forward[0] + right[0] * ndc_x * aspect * (fov / 2.0).tan() + up[0] * ndc_y * (fov / 2.0).tan(),
                    forward[1] + right[1] * ndc_x * aspect * (fov / 2.0).tan() + up[1] * ndc_y * (fov / 2.0).tan(),
                    forward[2] + right[2] * ndc_x * aspect * (fov / 2.0).tan() + up[2] * ndc_y * (fov / 2.0).tan(),
                ];

                // Normalize ray direction
                let ray_len = (ray_dir[0].powi(2) + ray_dir[1].powi(2) + ray_dir[2].powi(2)).sqrt();
                let ray_dir = [ray_dir[0] / ray_len, ray_dir[1] / ray_len, ray_dir[2] / ray_len];

                // Simple front-to-back compositing with transfer function
                let mut accum_color = [0.0f32, 0.0, 0.0];
                let mut accum_opacity = 0.0f32;
                let step_size = 0.5;
                let max_steps = (max_dim * 3.0 / step_size) as i32;

                for step in 0..max_steps {
                    if accum_opacity >= 0.95 {
                        break;
                    }

                    let t = step as f32 * step_size;
                    let pos = [
                        cam_x + ray_dir[0] * t,
                        cam_y + ray_dir[1] * t,
                        cam_z + ray_dir[2] * t,
                    ];

                    // Map to volume coordinates
                    let vx = ((pos[0] + 0.5) * max_dim) as i32;
                    let vy = ((pos[1] + 0.5) * max_dim) as i32;
                    let vz = ((pos[2] + 0.5) * max_dim) as i32;

                    if vx >= 0 && vx < vol_w as i32 &&
                       vy >= 0 && vy < vol_h as i32 &&
                       vz >= 0 && vz < vol_d as i32 {
                        let slice = &volume[vz as usize];
                        let idx = vy as usize * vol_w as usize + vx as usize;
                        if idx < slice.len() {
                            let sample = slice[idx] as f32 / 255.0;

                            // Apply transfer function (simple grayscale with opacity ramp)
                            let tf_opacity = (sample * 0.5).min(1.0) * step_size * 0.1;
                            let tf_color = [sample, sample, sample];

                            // Front-to-back compositing
                            let blend = tf_opacity * (1.0 - accum_opacity);
                            accum_color[0] += tf_color[0] * blend;
                            accum_color[1] += tf_color[1] * blend;
                            accum_color[2] += tf_color[2] * blend;
                            accum_opacity += blend;
                        }
                    }
                }

                let pixel_idx = (py * width + px) as usize;
                output[pixel_idx] = Rgba([
                    (accum_color[0] * 255.0).min(255.0) as u8,
                    (accum_color[1] * 255.0).min(255.0) as u8,
                    (accum_color[2] * 255.0).min(255.0) as u8,
                    255,
                ]);
            }
        }

        // Encode as PNG
        let image = RgbaImage::from_fn(width, height, |x, y| {
            output[(y * width + x) as usize]
        });

        let mut png_data = Vec::new();
        let encoder = image::codecs::png::PngEncoder::new(Cursor::new(&mut png_data));
        encoder
            .write_image(
                image.as_raw(),
                width,
                height,
                image::ExtendedColorType::Rgba8,
            )
            .map_err(|e| Error::RenderFailed(e.to_string()))?;

        Ok(png_data)
    }

    /// Render 3D volume using the native GPU path tracer (when available)
    /// Falls back to CPU ray casting when native renderer is not available.
    #[cfg(feature = "native-renderer")]
    pub fn render_3d_native(&self, viewport_id: Uuid, width: u32, height: u32) -> Result<Vec<u8>> {
        use std::ptr;

        let viewport = self.get_viewport(viewport_id)?;
        let bound = viewport
            .bound_series
            .as_ref()
            .ok_or(Error::ViewportNotBound)?;

        // Create native renderer (headless mode)
        let renderer = NativeRenderer::new(ptr::null_mut())
            .map_err(|e| Error::RenderFailed(format!("Failed to create native renderer: {}", e)))?;

        // Load volume data
        let volume_data = self.load_volume_data(viewport)?;

        let desc = VVVolumeDesc {
            width: viewport.image_width,
            height: viewport.image_height,
            depth: viewport.slice_count,
            format: VVPixelFormat::R16Unorm,
            spacing_x: 1.0,
            spacing_y: 1.0,
            spacing_z: 1.0,
        };

        // Convert i32 volume data to u16 bytes
        let volume_bytes: Vec<u8> = volume_data.iter()
            .flat_map(|&v| {
                let clamped = v.max(0).min(65535) as u16;
                clamped.to_le_bytes()
            })
            .collect();

        let native_volume = NativeVolume::new(&renderer, &desc, &volume_bytes)
            .map_err(|e| Error::RenderFailed(format!("Failed to create native volume: {}", e)))?;

        // Create viewport and bind volume
        let mut native_viewport = NativeViewport::new(&renderer)
            .map_err(|e| Error::RenderFailed(format!("Failed to create native viewport: {}", e)))?;

        native_viewport.bind_volume(&native_volume)
            .map_err(|e| Error::RenderFailed(format!("Failed to bind volume: {}", e)))?;

        // Set render mode to path tracing
        native_viewport.set_render_mode(VVRenderMode::VolumePath)
            .map_err(|e| Error::RenderFailed(format!("Failed to set render mode: {}", e)))?;

        // Set camera
        let cam = &viewport.camera;
        let cos_yaw = cam.yaw.cos() as f32;
        let sin_yaw = cam.yaw.sin() as f32;
        let cos_pitch = cam.pitch.cos() as f32;
        let sin_pitch = cam.pitch.sin() as f32;

        let camera = VVCamera {
            position: [
                cam.target[0] as f32 + cam.distance as f32 * cos_pitch * sin_yaw,
                cam.target[1] as f32 + cam.distance as f32 * sin_pitch,
                cam.target[2] as f32 + cam.distance as f32 * cos_pitch * cos_yaw,
            ],
            target: [cam.target[0] as f32, cam.target[1] as f32, cam.target[2] as f32],
            up: [0.0, 1.0, 0.0],
            fov_degrees: 45.0,
            near_plane: 0.1,
            far_plane: 100.0,
        };
        native_viewport.set_camera(&camera)
            .map_err(|e| Error::RenderFailed(format!("Failed to set camera: {}", e)))?;

        // Set window/level
        native_viewport.set_window_level(viewport.window_center as f32, viewport.window_width as f32)
            .map_err(|e| Error::RenderFailed(format!("Failed to set window/level: {}", e)))?;

        // Set transfer function
        let tf_points: Vec<VVTransferPoint> = viewport.transfer_function.iter().map(|node| {
            VVTransferPoint {
                intensity: node.intensity as f32 / 4096.0 + 0.25, // Normalize HU to 0-1
                r: node.color[0] as f32 / 255.0,
                g: node.color[1] as f32 / 255.0,
                b: node.color[2] as f32 / 255.0,
                a: node.opacity as f32,
            }
        }).collect();
        native_viewport.set_transfer_function(&tf_points)
            .map_err(|e| Error::RenderFailed(format!("Failed to set transfer function: {}", e)))?;

        // Render and get pixels (RGBA)
        let rgba_buffer = native_viewport.render_to_buffer(width, height)
            .map_err(|e| Error::RenderFailed(format!("Failed to render: {}", e)))?;

        // Encode as PNG
        let image = RgbaImage::from_raw(width, height, rgba_buffer)
            .ok_or_else(|| Error::RenderFailed("Failed to create image from buffer".to_string()))?;

        let mut png_data = Vec::new();
        let encoder = image::codecs::png::PngEncoder::new(Cursor::new(&mut png_data));
        encoder
            .write_image(
                image.as_raw(),
                width,
                height,
                image::ExtendedColorType::Rgba8,
            )
            .map_err(|e| Error::RenderFailed(e.to_string()))?;

        Ok(png_data)
    }

    /// Load all slices into a single volume buffer
    fn load_volume_data(&self, viewport: &Viewport) -> Result<Vec<i32>> {
        let bound = viewport
            .bound_series
            .as_ref()
            .ok_or(Error::ViewportNotBound)?;

        let slice_size = (viewport.image_width * viewport.image_height) as usize;
        let mut volume = Vec::with_capacity(slice_size * bound.data.instances.len());

        for instance_data in &bound.data.instances {
            let raw_pixels = Self::load_pixel_data(
                &instance_data.file_path,
                viewport.image_width,
                viewport.image_height,
                bound.data.bits_allocated,
            )?;
            volume.extend(raw_pixels);
        }

        Ok(volume)
    }

    /// Render 3D volume using wgpu GPU renderer (Metal on Apple Silicon)
    pub fn render_3d_gpu(&mut self, viewport_id: Uuid, width: u32, height: u32) -> Result<Vec<u8>> {
        // Ensure volume is cached first
        self.ensure_volume_cached(viewport_id)?;

        let viewport = self.get_viewport(viewport_id)?;

        let _bound = viewport
            .bound_series
            .as_ref()
            .ok_or(Error::ViewportNotBound)?;

        // Get cached volume data
        let cached = viewport
            .cached_volume
            .as_ref()
            .ok_or_else(|| Error::RenderFailed("Volume not cached".to_string()))?;

        // Get GPU renderer
        let gpu_renderer = gpu::get_gpu_renderer()
            .ok_or_else(|| Error::RenderFailed("GPU renderer not initialized".to_string()))?;

        // Convert cached i32 HU values to i16 for GPU upload
        let volume_i16: Vec<i16> = cached.raw_data.iter()
            .map(|&v| v.clamp(-32768, 32767) as i16)
            .collect();

        // Upload volume to GPU
        {
            let mut renderer = gpu_renderer.write();
            renderer.upload_volume(
                &volume_i16,
                cached.width,
                cached.height,
                cached.depth,
            );
        }

        // Render with current camera and window/level settings
        let cam = &viewport.camera;
        let renderer = gpu_renderer.read();

        let png_data = renderer.render(
            width,
            height,
            cam.yaw as f32,
            cam.pitch as f32,
            cam.distance as f32,
            viewport.window_center as f32,
            viewport.window_width as f32,
            [
                cached.width as f32,
                cached.height as f32,
                cached.depth as f32,
            ],
        ).map_err(|e| Error::RenderFailed(e))?;

        Ok(png_data)
    }

    /// Render 3D volume - uses GPU if available, native renderer if available, else CPU fallback
    pub fn render_3d_auto(&mut self, viewport_id: Uuid, width: u32, height: u32) -> Result<Vec<u8>> {
        // Try wgpu GPU renderer first (Metal on Apple Silicon)
        if gpu::get_gpu_renderer().is_some() {
            match self.render_3d_gpu(viewport_id, width, height) {
                Ok(data) => {
                    tracing::debug!("Rendered with wgpu GPU renderer");
                    return Ok(data);
                }
                Err(e) => {
                    tracing::warn!("GPU renderer failed, trying fallbacks: {}", e);
                }
            }
        }

        #[cfg(feature = "native-renderer")]
        {
            match self.render_3d_native(viewport_id, width, height) {
                Ok(data) => return Ok(data),
                Err(e) => {
                    tracing::warn!("Native renderer failed, falling back to CPU: {}", e);
                }
            }
        }

        // CPU fallback
        tracing::warn!("Using CPU fallback for 3D rendering (slow)");
        self.render_3d_to_png(viewport_id, width, height)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_window_level_transform() {
        // Test CT soft tissue window (center=40, width=400)
        let raw = vec![0, 500, 1000, 2000];
        let output = ViewportManager::apply_window_level(&raw, 1.0, -1024.0, 40.0, 400.0);

        // At slope=1, intercept=-1024:
        // raw=0 -> HU=-1024 -> below window -> 0
        // raw=500 -> HU=-524 -> below window -> 0
        // raw=1000 -> HU=-24 -> in window -> ~((40-200)-(-24))/(400) -> in window
        // raw=2000 -> HU=976 -> above window -> 255

        assert_eq!(output[0], 0);   // -1024 HU, below window
        assert_eq!(output[3], 255); // 976 HU, above window
    }

    #[test]
    fn test_create_viewport() {
        let mut manager = ViewportManager::new();
        let id = manager.create_viewport(Some("Test".to_string()));

        let viewport = manager.get_viewport(id).unwrap();
        assert_eq!(viewport.purpose, Some("Test".to_string()));
        assert_eq!(viewport.slice_index, 0);
    }
}
