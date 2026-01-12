//! GPU-accelerated volume rendering using wgpu
//!
//! Uses Metal backend on Apple Silicon for high-performance rendering.

use std::sync::Arc;
use parking_lot::RwLock;
use wgpu::util::DeviceExt;

/// GPU renderer state
pub struct GpuRenderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    render_pipeline: wgpu::RenderPipeline,
    volume_texture: Option<wgpu::Texture>,
    volume_bind_group: Option<wgpu::BindGroup>,
    bind_group_layout: wgpu::BindGroupLayout,
    uniform_buffer: wgpu::Buffer,
    sampler: wgpu::Sampler,
}

#[repr(C)]
#[derive(Debug, Copy, Clone, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniforms {
    inv_view_proj: [[f32; 4]; 4],
    camera_pos: [f32; 4],
    volume_dims: [f32; 4],
    window_center: f32,
    window_width: f32,
    step_size: f32,
    _padding: f32,
}

impl GpuRenderer {
    /// Create a new GPU renderer
    pub fn new() -> Result<Self, String> {
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
            backends: wgpu::Backends::METAL | wgpu::Backends::VULKAN,
            ..Default::default()
        });

        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
        }))
        .ok_or("Failed to find GPU adapter")?;

        tracing::info!("Using GPU adapter: {:?}", adapter.get_info().name);

        let (device, queue) = pollster::block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("VibeViewer GPU"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::default(),
                memory_hints: wgpu::MemoryHints::Performance,
            },
            None,
        ))
        .map_err(|e| format!("Failed to create device: {}", e))?;

        // Create bind group layout for volume rendering
        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Volume Bind Group Layout"),
            entries: &[
                // Uniforms
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                // Volume texture
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D3,
                        multisampled: false,
                    },
                    count: None,
                },
                // Sampler
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Volume Pipeline Layout"),
            bind_group_layouts: &[&bind_group_layout],
            push_constant_ranges: &[],
        });

        // Create shader
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Volume Shader"),
            source: wgpu::ShaderSource::Wgsl(VOLUME_SHADER.into()),
        });

        // Create render pipeline
        let render_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Volume Render Pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    blend: Some(wgpu::BlendState::REPLACE),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        // Create uniform buffer
        let uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Uniforms"),
            size: std::mem::size_of::<Uniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        // Create sampler
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("Volume Sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        Ok(Self {
            device,
            queue,
            render_pipeline,
            volume_texture: None,
            volume_bind_group: None,
            bind_group_layout,
            uniform_buffer,
            sampler,
        })
    }

    /// Upload volume data to GPU
    pub fn upload_volume(&mut self, data: &[i16], width: u32, height: u32, depth: u32) {
        // Normalize to 0-1 range (assuming CT data -1024 to 3071) and convert to f16
        // We use R16Float which supports filtering
        let normalized: Vec<u16> = data.iter().map(|&v| {
            let f = ((v as f32 + 1024.0) / 4095.0).clamp(0.0, 1.0);
            half::f16::from_f32(f).to_bits()
        }).collect();

        // Convert to bytes
        let bytes: Vec<u8> = normalized.iter().flat_map(|&h| h.to_le_bytes()).collect();

        // Create 3D texture with R16Float format (supports filtering)
        let texture = self.device.create_texture_with_data(
            &self.queue,
            &wgpu::TextureDescriptor {
                label: Some("Volume Texture"),
                size: wgpu::Extent3d { width, height, depth_or_array_layers: depth },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D3,
                format: wgpu::TextureFormat::R16Float,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            &bytes,
        );

        let texture_view = texture.create_view(&wgpu::TextureViewDescriptor::default());

        // Create bind group
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Volume Bind Group"),
            layout: &self.bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.uniform_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&texture_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        });

        self.volume_texture = Some(texture);
        self.volume_bind_group = Some(bind_group);
    }

    /// Render the volume to a PNG
    pub fn render(
        &self,
        width: u32,
        height: u32,
        yaw: f32,
        pitch: f32,
        distance: f32,
        window_center: f32,
        window_width: f32,
        volume_dims: [f32; 3],
    ) -> Result<Vec<u8>, String> {
        let bind_group = self.volume_bind_group.as_ref()
            .ok_or("No volume loaded")?;

        // Volume is centered at (0.5, 0.5, 0.5) in normalized coordinates
        let center = [0.5_f32, 0.5, 0.5];

        // Camera orbits around the center - need to be far enough outside the unit cube
        // With distance=2.0, we want camera at about 2.0 units from center
        let orbit_radius = distance;  // Don't scale down - keep full distance
        let cam_pos = [
            center[0] + orbit_radius * pitch.cos() * yaw.sin(),
            center[1] + orbit_radius * pitch.sin(),
            center[2] + orbit_radius * pitch.cos() * yaw.cos(),
        ];

        let view = look_at(cam_pos, center, [0.0, 1.0, 0.0]);
        let proj = perspective(45.0_f32.to_radians(), width as f32 / height as f32, 0.1, 100.0);
        let view_proj = mat4_mul(proj, view);
        let inv_view_proj = mat4_inverse(view_proj);

        // Normalize window/level from Hounsfield units to 0-1 range
        // CT range is typically -1024 to 3071 (4095 total range)
        let norm_center = (window_center + 1024.0) / 4095.0;
        let norm_width = window_width / 4095.0;

        let uniforms = Uniforms {
            inv_view_proj,
            camera_pos: [cam_pos[0], cam_pos[1], cam_pos[2], 1.0],
            volume_dims: [volume_dims[0], volume_dims[1], volume_dims[2], 1.0],
            window_center: norm_center,
            window_width: norm_width,
            step_size: 0.002,  // Smaller step size for better quality
            _padding: 0.0,
        };

        self.queue.write_buffer(&self.uniform_buffer, 0, bytemuck::bytes_of(&uniforms));

        // Create output texture
        let output_texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Output"),
            size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });

        let output_view = output_texture.create_view(&Default::default());

        // Create command encoder and render
        let mut encoder = self.device.create_command_encoder(&Default::default());

        {
            let mut render_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Volume Render Pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &output_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });

            render_pass.set_pipeline(&self.render_pipeline);
            render_pass.set_bind_group(0, bind_group, &[]);
            render_pass.draw(0..6, 0..1);
        }

        // Copy to buffer for readback
        let bytes_per_row = (width * 4 + 255) & !255;
        let output_buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Output Buffer"),
            size: (bytes_per_row * height) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &output_texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &output_buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(bytes_per_row),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        );

        self.queue.submit(std::iter::once(encoder.finish()));

        // Read back pixels
        let buffer_slice = output_buffer.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        buffer_slice.map_async(wgpu::MapMode::Read, move |result| {
            tx.send(result).unwrap();
        });
        self.device.poll(wgpu::Maintain::Wait);
        rx.recv().unwrap().map_err(|e| format!("Buffer map failed: {:?}", e))?;

        let data = buffer_slice.get_mapped_range();

        // Remove padding and create image
        let mut pixels = Vec::with_capacity((width * height * 4) as usize);
        for row in 0..height {
            let start = (row * bytes_per_row) as usize;
            let end = start + (width * 4) as usize;
            pixels.extend_from_slice(&data[start..end]);
        }
        drop(data);
        output_buffer.unmap();

        // Encode to PNG
        let img = image::RgbaImage::from_raw(width, height, pixels)
            .ok_or("Failed to create image")?;

        let mut png_data = Vec::new();
        {
            use image::ImageEncoder;
            let encoder = image::codecs::png::PngEncoder::new(&mut png_data);
            encoder.write_image(&img, width, height, image::ExtendedColorType::Rgba8)
                .map_err(|e| format!("PNG encode failed: {}", e))?;
        }

        Ok(png_data)
    }
}

// Matrix math helpers
fn look_at(eye: [f32; 3], target: [f32; 3], up: [f32; 3]) -> [[f32; 4]; 4] {
    let f = normalize(sub(target, eye));
    let r = normalize(cross(f, up));
    let u = cross(r, f);

    [
        [r[0], u[0], -f[0], 0.0],
        [r[1], u[1], -f[1], 0.0],
        [r[2], u[2], -f[2], 0.0],
        [-dot(r, eye), -dot(u, eye), dot(f, eye), 1.0],
    ]
}

fn perspective(fovy: f32, aspect: f32, near: f32, far: f32) -> [[f32; 4]; 4] {
    let f = 1.0 / (fovy / 2.0).tan();
    [
        [f / aspect, 0.0, 0.0, 0.0],
        [0.0, f, 0.0, 0.0],
        [0.0, 0.0, (far + near) / (near - far), -1.0],
        [0.0, 0.0, (2.0 * far * near) / (near - far), 0.0],
    ]
}

fn mat4_mul(a: [[f32; 4]; 4], b: [[f32; 4]; 4]) -> [[f32; 4]; 4] {
    let mut result = [[0.0; 4]; 4];
    for i in 0..4 {
        for j in 0..4 {
            for k in 0..4 {
                result[i][j] += a[i][k] * b[k][j];
            }
        }
    }
    result
}

fn mat4_inverse(m: [[f32; 4]; 4]) -> [[f32; 4]; 4] {
    // Simplified inverse for typical view-projection matrices
    let mut inv = [[0.0f32; 4]; 4];

    let s0 = m[0][0] * m[1][1] - m[1][0] * m[0][1];
    let s1 = m[0][0] * m[1][2] - m[1][0] * m[0][2];
    let s2 = m[0][0] * m[1][3] - m[1][0] * m[0][3];
    let s3 = m[0][1] * m[1][2] - m[1][1] * m[0][2];
    let s4 = m[0][1] * m[1][3] - m[1][1] * m[0][3];
    let s5 = m[0][2] * m[1][3] - m[1][2] * m[0][3];

    let c5 = m[2][2] * m[3][3] - m[3][2] * m[2][3];
    let c4 = m[2][1] * m[3][3] - m[3][1] * m[2][3];
    let c3 = m[2][1] * m[3][2] - m[3][1] * m[2][2];
    let c2 = m[2][0] * m[3][3] - m[3][0] * m[2][3];
    let c1 = m[2][0] * m[3][2] - m[3][0] * m[2][2];
    let c0 = m[2][0] * m[3][1] - m[3][0] * m[2][1];

    let det = s0 * c5 - s1 * c4 + s2 * c3 + s3 * c2 - s4 * c1 + s5 * c0;
    if det.abs() < 1e-10 {
        return [[1.0,0.0,0.0,0.0],[0.0,1.0,0.0,0.0],[0.0,0.0,1.0,0.0],[0.0,0.0,0.0,1.0]];
    }
    let inv_det = 1.0 / det;

    inv[0][0] = ( m[1][1] * c5 - m[1][2] * c4 + m[1][3] * c3) * inv_det;
    inv[0][1] = (-m[0][1] * c5 + m[0][2] * c4 - m[0][3] * c3) * inv_det;
    inv[0][2] = ( m[3][1] * s5 - m[3][2] * s4 + m[3][3] * s3) * inv_det;
    inv[0][3] = (-m[2][1] * s5 + m[2][2] * s4 - m[2][3] * s3) * inv_det;

    inv[1][0] = (-m[1][0] * c5 + m[1][2] * c2 - m[1][3] * c1) * inv_det;
    inv[1][1] = ( m[0][0] * c5 - m[0][2] * c2 + m[0][3] * c1) * inv_det;
    inv[1][2] = (-m[3][0] * s5 + m[3][2] * s2 - m[3][3] * s1) * inv_det;
    inv[1][3] = ( m[2][0] * s5 - m[2][2] * s2 + m[2][3] * s1) * inv_det;

    inv[2][0] = ( m[1][0] * c4 - m[1][1] * c2 + m[1][3] * c0) * inv_det;
    inv[2][1] = (-m[0][0] * c4 + m[0][1] * c2 - m[0][3] * c0) * inv_det;
    inv[2][2] = ( m[3][0] * s4 - m[3][1] * s2 + m[3][3] * s0) * inv_det;
    inv[2][3] = (-m[2][0] * s4 + m[2][1] * s2 - m[2][3] * s0) * inv_det;

    inv[3][0] = (-m[1][0] * c3 + m[1][1] * c1 - m[1][2] * c0) * inv_det;
    inv[3][1] = ( m[0][0] * c3 - m[0][1] * c1 + m[0][2] * c0) * inv_det;
    inv[3][2] = (-m[3][0] * s3 + m[3][1] * s1 - m[3][2] * s0) * inv_det;
    inv[3][3] = ( m[2][0] * s3 - m[2][1] * s1 + m[2][2] * s0) * inv_det;

    inv
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn normalize(v: [f32; 3]) -> [f32; 3] {
    let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if len > 0.0 { [v[0] / len, v[1] / len, v[2] / len] } else { v }
}

/// Global GPU renderer instance
static GPU_RENDERER: std::sync::OnceLock<Arc<RwLock<GpuRenderer>>> = std::sync::OnceLock::new();

pub fn get_gpu_renderer() -> Option<Arc<RwLock<GpuRenderer>>> {
    GPU_RENDERER.get().cloned()
}

pub fn init_gpu_renderer() -> Result<(), String> {
    let renderer = GpuRenderer::new()?;
    GPU_RENDERER.set(Arc::new(RwLock::new(renderer)))
        .map_err(|_| "GPU renderer already initialized".to_string())
}

const VOLUME_SHADER: &str = r#"
struct Uniforms {
    inv_view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    volume_dims: vec4<f32>,
    window_center: f32,  // Normalized to 0-1
    window_width: f32,   // Normalized to 0-1
    step_size: f32,
    _padding: f32,
}

@group(0) @binding(0) var<uniform> uniforms: Uniforms;
@group(0) @binding(1) var volume_texture: texture_3d<f32>;
@group(0) @binding(2) var volume_sampler: sampler;

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn vs_main(@builtin(vertex_index) vertex_index: u32) -> VertexOutput {
    // Full-screen quad
    var positions = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>( 1.0, -1.0),
        vec2<f32>( 1.0,  1.0),
        vec2<f32>(-1.0, -1.0),
        vec2<f32>( 1.0,  1.0),
        vec2<f32>(-1.0,  1.0),
    );

    let pos = positions[vertex_index];
    var output: VertexOutput;
    output.position = vec4<f32>(pos, 0.0, 1.0);
    output.uv = pos * 0.5 + 0.5;  // Convert to 0-1 range

    return output;
}

fn intersect_box(ray_origin: vec3<f32>, ray_dir: vec3<f32>) -> vec2<f32> {
    let box_min = vec3<f32>(0.0);
    let box_max = vec3<f32>(1.0);

    let inv_dir = 1.0 / ray_dir;
    let t1 = (box_min - ray_origin) * inv_dir;
    let t2 = (box_max - ray_origin) * inv_dir;

    let tmin = min(t1, t2);
    let tmax = max(t1, t2);

    let t_enter = max(max(tmin.x, tmin.y), tmin.z);
    let t_exit = min(min(tmax.x, tmax.y), tmax.z);

    return vec2<f32>(max(t_enter, 0.0), t_exit);
}

fn sample_volume(pos: vec3<f32>) -> f32 {
    return textureSample(volume_texture, volume_sampler, pos).r;
}

fn apply_window(value: f32) -> f32 {
    // Window center and width are already normalized to 0-1 range
    let half_width = uniforms.window_width * 0.5;
    let low = uniforms.window_center - half_width;
    let high = uniforms.window_center + half_width;
    return clamp((value - low) / max(high - low, 0.001), 0.0, 1.0);
}

// CT transfer function - creates bone/tissue visualization
fn transfer_function(raw_intensity: f32) -> vec4<f32> {
    // Apply window/level
    let windowed = apply_window(raw_intensity);

    // CT-specific transfer function
    // raw_intensity is normalized: 0 = -1024 HU, 0.25 = 0 HU, 0.5 = 1024 HU, 1.0 = 3071 HU
    // Key thresholds:
    //   Air: < -500 HU = < 0.128 normalized
    //   Soft tissue: -100 to +100 HU = 0.226 to 0.275 normalized
    //   Muscle/organs: +10 to +60 HU = 0.253 to 0.265 normalized
    //   Blood: +30 to +45 HU = 0.257 to 0.261 normalized
    //   Bone: > +300 HU = > 0.323 normalized
    //   Contrast: +100 to +400 HU = 0.275 to 0.348 normalized

    var color = vec3<f32>(windowed);
    var opacity = 0.0;

    let hu_normalized = raw_intensity;

    if hu_normalized < 0.10 {
        // Air - fully transparent
        opacity = 0.0;
    } else if hu_normalized < 0.22 {
        // Fat/lung tissue - very transparent
        let t = (hu_normalized - 0.10) / (0.22 - 0.10);
        color = vec3<f32>(0.3, 0.25, 0.2);
        opacity = t * 0.01;
    } else if hu_normalized < 0.30 {
        // Soft tissue - flesh color with visible opacity
        let t = (hu_normalized - 0.22) / (0.30 - 0.22);
        color = mix(vec3<f32>(0.7, 0.5, 0.4), vec3<f32>(0.95, 0.8, 0.7), t);
        opacity = 0.03 + t * 0.07;  // Increased opacity
    } else if hu_normalized < 0.40 {
        // Contrast-enhanced tissue / dense organs
        let t = (hu_normalized - 0.30) / (0.40 - 0.30);
        color = mix(vec3<f32>(0.95, 0.8, 0.7), vec3<f32>(1.0, 0.95, 0.9), t);
        opacity = 0.1 + t * 0.15;  // Higher opacity for contrast
    } else {
        // Bone - bright white with high opacity
        let t = min((hu_normalized - 0.40) / 0.25, 1.0);
        color = vec3<f32>(1.0, 1.0, 0.98);
        opacity = 0.25 + t * 0.35;  // Much higher for bone visibility
    }

    return vec4<f32>(color, opacity);
}

// Simple gradient-based shading
fn compute_gradient(pos: vec3<f32>) -> vec3<f32> {
    let eps = 0.01;
    let dx = sample_volume(pos + vec3<f32>(eps, 0.0, 0.0)) - sample_volume(pos - vec3<f32>(eps, 0.0, 0.0));
    let dy = sample_volume(pos + vec3<f32>(0.0, eps, 0.0)) - sample_volume(pos - vec3<f32>(0.0, eps, 0.0));
    let dz = sample_volume(pos + vec3<f32>(0.0, 0.0, eps)) - sample_volume(pos - vec3<f32>(0.0, 0.0, eps));
    return normalize(vec3<f32>(dx, dy, dz) + vec3<f32>(0.0001));
}

@fragment
fn fs_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let cam_pos = uniforms.camera_pos.xyz;

    // Ray direction from camera through pixel
    let ndc = vec4<f32>(input.uv * 2.0 - 1.0, 1.0, 1.0);
    let world_pos = uniforms.inv_view_proj * ndc;
    let ray_target = world_pos.xyz / world_pos.w;
    let ray_dir = normalize(ray_target - cam_pos);

    let t_range = intersect_box(cam_pos, ray_dir);

    if t_range.x >= t_range.y {
        // No intersection - gradient background
        let bg = mix(vec3<f32>(0.15, 0.18, 0.22), vec3<f32>(0.08, 0.10, 0.14), input.uv.y);
        return vec4<f32>(bg, 1.0);
    }

    // Volume rendering with front-to-back compositing
    // Renders ALL tissue with varying opacity for path-tracing look
    var accumulated_color = vec3<f32>(0.0);
    var accumulated_alpha = 0.0;

    var t = t_range.x;
    let step_size = uniforms.step_size;
    let max_steps = 400;

    // Two light sources for better illumination
    let light_dir1 = normalize(vec3<f32>(0.5, 0.8, 0.3));
    let light_dir2 = normalize(vec3<f32>(-0.3, 0.5, -0.5));

    for (var i = 0; i < max_steps; i++) {
        if t >= t_range.y || accumulated_alpha >= 0.95 {
            break;
        }

        let pos = cam_pos + ray_dir * t;

        if pos.x >= 0.0 && pos.x <= 1.0 && pos.y >= 0.0 && pos.y <= 1.0 && pos.z >= 0.0 && pos.z <= 1.0 {
            let intensity = sample_volume(pos);

            // Full tissue transfer function - renders everything visible
            var opacity: f32;
            var color: vec3<f32>;

            if intensity < 0.12 {
                // Air (< -500 HU) - fully transparent
                opacity = 0.0;
                color = vec3<f32>(0.0);
            } else if intensity < 0.22 {
                // Lung/fat tissue - very low opacity, dark
                let t_tissue = (intensity - 0.12) / 0.10;
                opacity = t_tissue * 0.008;
                color = vec3<f32>(0.3, 0.25, 0.2);
            } else if intensity < 0.28 {
                // Soft tissue (muscle, organs) - low opacity, flesh tones
                let t_tissue = (intensity - 0.22) / 0.06;
                opacity = 0.01 + t_tissue * 0.02;
                color = mix(vec3<f32>(0.6, 0.45, 0.4), vec3<f32>(0.85, 0.65, 0.55), t_tissue);
            } else if intensity < 0.35 {
                // Dense soft tissue / contrast - medium opacity
                let t_tissue = (intensity - 0.28) / 0.07;
                opacity = 0.03 + t_tissue * 0.08;
                color = mix(vec3<f32>(0.85, 0.65, 0.55), vec3<f32>(0.95, 0.85, 0.75), t_tissue);
            } else if intensity < 0.45 {
                // Bone - high opacity, cream/white
                let t_bone = (intensity - 0.35) / 0.10;
                opacity = 0.15 + t_bone * 0.25;
                color = mix(vec3<f32>(0.92, 0.88, 0.8), vec3<f32>(1.0, 0.98, 0.95), t_bone);
            } else {
                // Dense bone - very high opacity, bright white
                opacity = 0.5;
                color = vec3<f32>(1.0, 1.0, 0.98);
            }

            if opacity > 0.001 {
                // Gradient-based shading with two lights
                let gradient = compute_gradient(pos);
                let ndotl1 = max(dot(gradient, light_dir1), 0.0);
                let ndotl2 = max(dot(gradient, light_dir2), 0.0);
                let ambient = 0.35;
                let shading = ambient + 0.45 * ndotl1 + 0.2 * ndotl2;

                // Add subsurface scattering approximation for soft tissue
                let scatter = 0.0;
                if intensity < 0.35 {
                    // Soft tissue gets some backlight scattering
                    let back_scatter = max(-dot(gradient, ray_dir), 0.0);
                    let scatter_color = vec3<f32>(0.9, 0.6, 0.5) * back_scatter * 0.15;
                    color = color + scatter_color;
                }

                color = color * shading;

                // Front-to-back compositing
                let weight = opacity * (1.0 - accumulated_alpha);
                accumulated_color += weight * color;
                accumulated_alpha += weight;
            }
        }

        t += step_size;
    }

    // Gradient background
    let bg = mix(vec3<f32>(0.15, 0.18, 0.22), vec3<f32>(0.08, 0.10, 0.14), input.uv.y);

    // Blend with background
    let final_color = mix(bg, accumulated_color, min(accumulated_alpha * 1.2, 1.0));

    // Tone mapping and gamma
    let mapped = final_color / (final_color + vec3<f32>(0.5));
    let gamma_color = pow(mapped, vec3<f32>(0.85));

    return vec4<f32>(gamma_color, 1.0);
}
"#;
