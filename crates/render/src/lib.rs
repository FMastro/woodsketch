//! wgpu viewport renderer. Draws a [`Scene`] into an offscreen, multisampled texture that the
//! UI shows as an image. Rendering offscreen gives the viewport its own depth buffer and MSAA,
//! independent of egui's render pass.

pub mod picture;
mod scene;

pub use scene::{Batch, Color, DashedVertex, FaceVertex, ImageVertex, LineVertex, Placement, Scene, SceneGuide, SceneImage, guide_vertices, srgb};

use std::collections::HashMap;

use glam::{Mat4, Vec3};
use wgpu::util::DeviceExt;

/// The format egui samples registered textures in.
pub const OUTPUT_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;
const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const SAMPLE_COUNT: u32 = 4;
/// Size of the `Globals` uniform: the view-projection matrix, the eye position (a vec4), the
/// inverse view-projection matrix, the viewport (pixels and pixels per point) and the sky's
/// three colors (vec4s).
const GLOBALS_SIZE: u64 = 208;

/// The sky behind the drawing, in linear colors: at the horizon, overhead, and the ground below
/// the horizon.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sky {
    pub horizon: Color,
    pub zenith: Color,
    pub ground: Color,
}

impl Sky {
    /// SketchUp's: pale blue at the horizon to light blue overhead, a near-white ground.
    pub fn light() -> Self {
        Self { horizon: srgb(233, 240, 246), zenith: srgb(175, 207, 233), ground: srgb(250, 250, 249) }
    }

    /// For dark mode: a dusk sky and a dark ground, easy on the eyes at night. Given as they
    /// appear: egui shows the viewport image's linear values as they are, which barely changes
    /// the light sky but would turn these dark colors black if they were converted.
    pub fn dark() -> Self {
        let shown = |r: u8, g: u8, b: u8| [f32::from(r) / 255.0, f32::from(g) / 255.0, f32::from(b) / 255.0, 1.0];
        Self { horizon: shown(70, 78, 92), zenith: shown(34, 42, 58), ground: shown(50, 51, 54) }
    }
}

pub struct ViewportRenderer {
    sky_pipeline: wgpu::RenderPipeline,
    background_line_pipeline: wgpu::RenderPipeline,
    line_pipeline: wgpu::RenderPipeline,
    globals: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    background_lines: GpuBuffer,
    lines: GpuBuffer,
    /// The drawing: meshes in their own coordinates, drawn at each placement of their batch.
    placed_line_pipeline: wgpu::RenderPipeline,
    placed_face_pipeline: wgpu::RenderPipeline,
    mesh_faces: GpuBuffer,
    mesh_lines: GpuBuffer,
    placements: GpuBuffer,
    batches: Vec<Batch>,
    dashed_pipeline: wgpu::RenderPipeline,
    /// Guides in world coordinates, made into dashed lines each frame for the camera.
    guides: Vec<SceneGuide>,
    selected_face_pipeline: wgpu::RenderPipeline,
    selected_faces: GpuBuffer,
    selected_lines: GpuBuffer,
    selected_guides: Vec<SceneGuide>,
    /// Reference images: a vertex buffer and a texture each (see [`Pictures`]).
    image_pipeline: wgpu::RenderPipeline,
    images: Vec<(GpuBuffer, u64)>,
    pictures: Pictures,
    targets: Option<Targets>,
    background: wgpu::Color,
    /// Light or dark (set it for the theme).
    pub sky: Sky,
}

struct GpuBuffer {
    buffer: wgpu::Buffer,
    vertex_count: u32,
}

/// The textures reference images are drawn from, kept by the key of the file they were read from
/// ([`woodsketch_doc::image::Shown::key`]) rather than by which image in the drawing they are:
/// the drawing is rebuilt on every edit, and a photo should be uploaded to the card once, not
/// once a keystroke. A key no image uses any more is dropped with its texture.
struct Pictures {
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    bound: HashMap<u64, wgpu::BindGroup>,
}

impl Pictures {
    fn new(device: &wgpu::Device) -> Self {
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("viewport picture"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("viewport picture"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        Self { layout, sampler, bound: HashMap::new() }
    }

    /// Make sure every picture in `scene` is on the card, and let go of the ones that left.
    fn take(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, scene: &Scene) -> Vec<(GpuBuffer, u64)> {
        let mut images = Vec::new();
        for image in &scene.images {
            let picture = &image.picture;
            self.bound.entry(picture.key).or_insert_with(|| {
                let [width, height] = picture.size;
                let texture = device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("viewport picture"),
                    size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    // The pixels are sRGB, which is what makes the sample arrive linear, as the
                    // rest of this renderer's colors are.
                    format: wgpu::TextureFormat::Rgba8UnormSrgb,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                    view_formats: &[],
                });
                queue.write_texture(
                    texture.as_image_copy(),
                    &picture.rgba,
                    wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(width * 4), rows_per_image: Some(height) },
                    wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
                );
                let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
                device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("viewport picture"),
                    layout: &self.layout,
                    entries: &[
                        wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&view) },
                        wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
                    ],
                })
            });
            images.push((GpuBuffer::new(device, "viewport image", &image.vertices), picture.key));
        }
        let shown: std::collections::HashSet<u64> = scene.images.iter().map(|i| i.picture.key).collect();
        self.bound.retain(|key, _| shown.contains(key));
        images
    }
}

/// Size-dependent textures, recreated when the viewport is resized.
struct Targets {
    size: [u32; 2],
    msaa_color: wgpu::TextureView,
    depth: wgpu::TextureView,
    output: wgpu::TextureView,
    /// The output itself, to copy out of (`read_pixels`).
    output_texture: wgpu::Texture,
}

impl ViewportRenderer {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, scene: &Scene) -> Self {
        let shader = device.create_shader_module(wgpu::include_wgsl!("shader.wgsl"));

        let globals = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("viewport globals"),
            size: GLOBALS_SIZE,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("viewport globals"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: wgpu::BufferSize::new(GLOBALS_SIZE),
                },
                count: None,
            }],
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("viewport globals"),
            layout: &bind_group_layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: globals.as_entire_binding() }],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("viewport"),
            bind_group_layouts: &[Some(&bind_group_layout)],
            immediate_size: 0,
        });

        let line_attributes = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x4];
        let line_spec = |label, depth_write| PipelineSpec {
            label,
            vertex_entry: "vs_line",
            fragment_entry: "fs_line",
            stride: size_of::<LineVertex>(),
            attributes: &line_attributes,
            placed: false,
            topology: wgpu::PrimitiveTopology::LineList,
            // Edges drawn exactly on a face must win the depth test against it.
            depth_compare: wgpu::CompareFunction::LessEqual,
            depth_write,
            depth_bias: wgpu::DepthBiasState::default(),
        };
        let line_pipeline = create_pipeline(device, &layout, &shader, line_spec("viewport lines", true));
        let background_line_pipeline = create_pipeline(device, &layout, &shader, line_spec("viewport background lines", false));
        let placed_line_pipeline = create_pipeline(
            device,
            &layout,
            &shader,
            PipelineSpec { vertex_entry: "vs_line_placed", placed: true, ..line_spec("viewport placed lines", true) },
        );

        let face_attributes = wgpu::vertex_attr_array![
            0 => Float32x3, 1 => Float32x3, 2 => Float32x4, 3 => Float32x4
        ];
        let dashed_attributes = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x4, 2 => Float32x3, 3 => Float32];
        let dashed_pipeline = create_pipeline(
            device,
            &layout,
            &shader,
            PipelineSpec {
                label: "viewport guides",
                vertex_entry: "vs_dashed",
                fragment_entry: "fs_dashed",
                stride: size_of::<DashedVertex>(),
                attributes: &dashed_attributes,
                placed: false,
                topology: wgpu::PrimitiveTopology::LineList,
                // Faces hide guides; a guide lying on a face still shows (faces are biased back).
                depth_compare: wgpu::CompareFunction::LessEqual,
                depth_write: false,
                depth_bias: wgpu::DepthBiasState::default(),
            },
        );
        let placed_face_pipeline = create_pipeline(
            device,
            &layout,
            &shader,
            PipelineSpec {
                label: "viewport faces",
                vertex_entry: "vs_face_placed",
                fragment_entry: "fs_face",
                stride: size_of::<FaceVertex>(),
                attributes: &face_attributes,
                placed: true,
                topology: wgpu::PrimitiveTopology::TriangleList,
                depth_compare: wgpu::CompareFunction::Less,
                depth_write: true,
                // Push faces slightly back so their own edges never z-fight with them.
                depth_bias: wgpu::DepthBiasState { constant: 2, slope_scale: 2.0, clamp: 0.0 },
            },
        );

        // The selection's tinted faces, redrawn over the faces. They're built on the CPU from the
        // flattened view while the faces are placed on the GPU, so a face with a notched outline
        // (dovetails) can be split into different triangles at a hair's different depth; unbiased,
        // the tint sits just in front of the (biased-back) faces, so it never z-fights with them.
        let selected_face_pipeline = create_pipeline(
            device,
            &layout,
            &shader,
            PipelineSpec {
                label: "viewport selected faces",
                vertex_entry: "vs_face",
                fragment_entry: "fs_face",
                stride: size_of::<FaceVertex>(),
                attributes: &face_attributes,
                placed: false,
                topology: wgpu::PrimitiveTopology::TriangleList,
                depth_compare: wgpu::CompareFunction::LessEqual,
                depth_write: false,
                depth_bias: wgpu::DepthBiasState::default(),
            },
        );

        let mut pictures = Pictures::new(device);
        let image_pipeline = create_image_pipeline(device, &bind_group_layout, &pictures.layout, &shader);
        let images = pictures.take(device, queue, scene);

        let [r, g, b, _] = srgb(250, 250, 250);
        Self {
            image_pipeline,
            images,
            pictures,
            selected_face_pipeline,
            selected_faces: GpuBuffer::new(device, "viewport selected faces", &scene.selected_faces),
            selected_lines: GpuBuffer::new(device, "viewport selected lines", &scene.selected_lines),
            selected_guides: scene.selected_guides.clone(),
            sky_pipeline: create_sky_pipeline(device, &layout, &shader),
            background_line_pipeline,
            line_pipeline,
            placed_line_pipeline,
            placed_face_pipeline,
            mesh_faces: GpuBuffer::new(device, "viewport mesh faces", &scene.mesh_faces),
            mesh_lines: GpuBuffer::new(device, "viewport mesh lines", &scene.mesh_lines),
            placements: GpuBuffer::new(device, "viewport placements", &scene.placements),
            batches: scene.batches.clone(),
            globals,
            bind_group,
            background_lines: GpuBuffer::new(device, "viewport background lines", &scene.background_lines),
            lines: GpuBuffer::new(device, "viewport lines", &scene.lines),
            dashed_pipeline,
            guides: scene.guides.clone(),
            targets: None,
            background: wgpu::Color { r: r.into(), g: g.into(), b: b.into(), a: 1.0 },
            sky: Sky::light(),
        }
    }

    /// Replace the geometry being drawn.
    pub fn set_scene(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, scene: &Scene) {
        self.images = self.pictures.take(device, queue, scene);
        self.background_lines = GpuBuffer::new(device, "viewport background lines", &scene.background_lines);
        self.lines = GpuBuffer::new(device, "viewport lines", &scene.lines);
        self.mesh_faces = GpuBuffer::new(device, "viewport mesh faces", &scene.mesh_faces);
        self.mesh_lines = GpuBuffer::new(device, "viewport mesh lines", &scene.mesh_lines);
        self.placements = GpuBuffer::new(device, "viewport placements", &scene.placements);
        self.batches = scene.batches.clone();
        self.guides = scene.guides.clone();
        self.set_selection(device, scene);
    }

    /// Replace just the selection highlight (`scene` built with [`Scene::add_selection`]):
    /// selecting doesn't rebuild the whole drawing.
    pub fn set_selection(&mut self, device: &wgpu::Device, scene: &Scene) {
        self.selected_faces = GpuBuffer::new(device, "viewport selected faces", &scene.selected_faces);
        self.selected_lines = GpuBuffer::new(device, "viewport selected lines", &scene.selected_lines);
        self.selected_guides = scene.selected_guides.clone();
    }

    /// Render one frame at `size` physical pixels. Returns `true` when the output texture was
    /// recreated, in which case the caller must re-register [`Self::output_view`] with egui.
    pub fn render(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, size: [u32; 2], view_proj: Mat4, eye: Vec3, pixels_per_point: f32) -> bool {
        let size = [size[0].max(1), size[1].max(1)];
        let resized = self.targets.as_ref().is_none_or(|t| t.size != size);
        if resized {
            self.targets = Some(Targets::new(device, size));
        }
        let targets = self.targets.as_ref().expect("targets were just created");

        let mut globals = [0.0_f32; 52];
        globals[..16].copy_from_slice(&view_proj.to_cols_array());
        globals[16..19].copy_from_slice(&eye.to_array());
        globals[20..36].copy_from_slice(&view_proj.inverse().to_cols_array());
        globals[36..39].copy_from_slice(&[size[0] as f32, size[1] as f32, pixels_per_point]);
        for (i, color) in [self.sky.horizon, self.sky.zenith, self.sky.ground].into_iter().enumerate() {
            globals[40 + 4 * i..44 + 4 * i].copy_from_slice(&color);
        }
        let all_guides: Vec<SceneGuide> = self.guides.iter().chain(&self.selected_guides).cloned().collect();
        let dashed = GpuBuffer::new(device, "viewport guides", &guide_vertices(&all_guides, view_proj, eye));
        queue.write_buffer(&self.globals, 0, bytemuck::cast_slice(&globals));

        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("viewport") });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("viewport"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &targets.msaa_color,
                    depth_slice: None,
                    resolve_target: Some(&targets.output),
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(self.background), store: wgpu::StoreOp::Discard },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &targets.depth,
                    depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Discard }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_bind_group(0, &self.bind_group, &[]);
            pass.set_pipeline(&self.sky_pipeline);
            pass.draw(0..3, 0..1);
            let draw = |pass: &mut wgpu::RenderPass<'_>, pipeline, buffer: &GpuBuffer| {
                if buffer.vertex_count > 0 {
                    pass.set_pipeline(pipeline);
                    pass.set_vertex_buffer(0, buffer.buffer.slice(..));
                    pass.draw(0..buffer.vertex_count, 0..1);
                }
            };
            // Each mesh once per batch, at all of the batch's placements.
            let draw_placed = |pass: &mut wgpu::RenderPass<'_>, pipeline, mesh: &GpuBuffer, range: fn(&Batch) -> std::ops::Range<u32>| {
                if mesh.vertex_count == 0 {
                    return;
                }
                pass.set_pipeline(pipeline);
                pass.set_vertex_buffer(0, mesh.buffer.slice(..));
                pass.set_vertex_buffer(1, self.placements.buffer.slice(..));
                for batch in &self.batches {
                    let vertices = range(batch);
                    if !vertices.is_empty() {
                        pass.draw(vertices, batch.placements.clone());
                    }
                }
            };
            draw(&mut pass, &self.background_line_pipeline, &self.background_lines);
            draw_placed(&mut pass, &self.placed_face_pipeline, &self.mesh_faces, |b| b.faces.clone());
            // Over the rectangles they belong to, under the drawing's edges, so a reference
            // image's own border still shows as an edge you can snap to.
            for (buffer, key) in &self.images {
                if let Some(bound) = self.pictures.bound.get(key) {
                    pass.set_pipeline(&self.image_pipeline);
                    pass.set_bind_group(1, bound, &[]);
                    pass.set_vertex_buffer(0, buffer.buffer.slice(..));
                    pass.draw(0..buffer.vertex_count, 0..1);
                }
            }
            draw_placed(&mut pass, &self.placed_line_pipeline, &self.mesh_lines, |b| b.lines.clone());
            draw(&mut pass, &self.line_pipeline, &self.lines);
            draw(&mut pass, &self.selected_face_pipeline, &self.selected_faces);
            draw(&mut pass, &self.line_pipeline, &self.selected_lines);
            draw(&mut pass, &self.dashed_pipeline, &dashed);
        }
        queue.submit([encoder.finish()]);
        resized
    }

    /// The resolved frame, ready to sample. `None` before the first [`Self::render`].
    pub fn output_view(&self) -> Option<&wgpu::TextureView> {
        self.targets.as_ref().map(|t| &t.output)
    }

    /// The last frame's pixels: `(width, height, rgba)`, 8 bits a channel, sRGB, rows top to
    /// bottom. For rendering a picture without a window (the command line, an agent checking
    /// its work); waits for the GPU.
    pub fn read_pixels(&self, device: &wgpu::Device, queue: &wgpu::Queue) -> Option<(u32, u32, Vec<u8>)> {
        let targets = self.targets.as_ref()?;
        let [width, height] = targets.size;
        // Rows are copied padded to 256 bytes.
        let row = width * 4;
        let padded = row.div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT) * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("viewport readback"),
            size: u64::from(padded) * u64::from(height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("viewport readback") });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo { texture: &targets.output_texture, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(padded), rows_per_image: Some(height) },
            },
            wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        );
        queue.submit([encoder.finish()]);
        let slice = buffer.slice(..);
        slice.map_async(wgpu::MapMode::Read, |_| {});
        device.poll(wgpu::PollType::Wait { submission_index: None, timeout: None }).ok()?;
        let data = slice.get_mapped_range().ok()?;
        let mut pixels = Vec::with_capacity((row * height) as usize);
        for y in 0..height as usize {
            let start = y * padded as usize;
            pixels.extend_from_slice(&data[start..start + row as usize]);
        }
        Some((width, height, pixels))
    }
}

impl GpuBuffer {
    fn new<const N: usize>(device: &wgpu::Device, label: &str, vertices: &[[f32; N]]) -> Self {
        Self {
            buffer: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(label),
                // wgpu rejects zero-sized vertex buffers, so pad an empty scene.
                contents: if vertices.is_empty() { &[0; 4] } else { bytemuck::cast_slice(vertices) },
                usage: wgpu::BufferUsages::VERTEX,
            }),
            vertex_count: vertices.len() as u32,
        }
    }
}

impl Targets {
    fn new(device: &wgpu::Device, size: [u32; 2]) -> Self {
        let make = |label, format, sample_count, usage| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
            })
        };
        let texture = |label, format, sample_count, usage| make(label, format, sample_count, usage).create_view(&wgpu::TextureViewDescriptor::default());
        let output_texture = make(
            "viewport output",
            OUTPUT_FORMAT,
            1,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_SRC,
        );
        Self {
            size,
            msaa_color: texture("viewport msaa color", OUTPUT_FORMAT, SAMPLE_COUNT, wgpu::TextureUsages::RENDER_ATTACHMENT),
            depth: texture("viewport depth", DEPTH_FORMAT, SAMPLE_COUNT, wgpu::TextureUsages::RENDER_ATTACHMENT),
            output: output_texture.create_view(&wgpu::TextureViewDescriptor::default()),
            output_texture,
        }
    }
}

/// A placement's matrix columns and fade (`vs_*_placed` in the shader).
const PLACEMENT_ATTRIBUTES: [wgpu::VertexAttribute; 5] = wgpu::vertex_attr_array![4 => Float32x4, 5 => Float32x4, 6 => Float32x4, 7 => Float32x4, 8 => Float32];

struct PipelineSpec<'a> {
    label: &'a str,
    vertex_entry: &'a str,
    fragment_entry: &'a str,
    stride: usize,
    attributes: &'a [wgpu::VertexAttribute],
    /// Drawn at placements: a second, per-instance buffer of [`Placement`]s.
    placed: bool,
    topology: wgpu::PrimitiveTopology,
    depth_compare: wgpu::CompareFunction,
    depth_write: bool,
    depth_bias: wgpu::DepthBiasState,
}

fn create_pipeline(device: &wgpu::Device, layout: &wgpu::PipelineLayout, shader: &wgpu::ShaderModule, spec: PipelineSpec<'_>) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(spec.label),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some(spec.vertex_entry),
            compilation_options: Default::default(),
            buffers: &[
                Some(wgpu::VertexBufferLayout { array_stride: spec.stride as u64, step_mode: wgpu::VertexStepMode::Vertex, attributes: spec.attributes }),
                spec.placed.then_some(wgpu::VertexBufferLayout {
                    array_stride: size_of::<Placement>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &PLACEMENT_ATTRIBUTES,
                }),
            ][..if spec.placed { 2 } else { 1 }],
        },
        primitive: wgpu::PrimitiveState {
            topology: spec.topology,
            // SketchUp faces are two-sided.
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(spec.depth_write),
            depth_compare: Some(spec.depth_compare),
            stencil: wgpu::StencilState::default(),
            bias: spec.depth_bias,
        }),
        multisample: wgpu::MultisampleState { count: SAMPLE_COUNT, ..Default::default() },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some(spec.fragment_entry),
            compilation_options: Default::default(),
            targets: &[Some(OUTPUT_FORMAT.into())],
        }),
        multiview_mask: None,
        cache: None,
    })
}

/// A reference image: a textured quad in world coordinates. Its own pipeline layout, since it is
/// the only thing here that samples a texture, and alpha blended so a PNG with transparent parts
/// (and a faded one, outside the group being edited) shows what is behind it.
fn create_image_pipeline(
    device: &wgpu::Device,
    globals: &wgpu::BindGroupLayout,
    picture: &wgpu::BindGroupLayout,
    shader: &wgpu::ShaderModule,
) -> wgpu::RenderPipeline {
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("viewport image"),
        bind_group_layouts: &[Some(globals), Some(picture)],
        immediate_size: 0,
    });
    let attributes = wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x2, 2 => Float32];
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("viewport image"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_image"),
            compilation_options: Default::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: size_of::<ImageVertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &attributes,
            })],
        },
        primitive: wgpu::PrimitiveState { topology: wgpu::PrimitiveTopology::TriangleList, cull_mode: None, ..Default::default() },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            // The rectangle under it has already written depth (pushed back, as faces are), so
            // the picture lands in front of it and anything nearer still covers the picture.
            depth_write_enabled: Some(false),
            depth_compare: Some(wgpu::CompareFunction::LessEqual),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState { count: SAMPLE_COUNT, ..Default::default() },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs_image"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: OUTPUT_FORMAT,
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

/// The sky: one screen-covering triangle from the vertex index, behind everything.
fn create_sky_pipeline(device: &wgpu::Device, layout: &wgpu::PipelineLayout, shader: &wgpu::ShaderModule) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("viewport sky"),
        layout: Some(layout),
        vertex: wgpu::VertexState { module: shader, entry_point: Some("vs_sky"), compilation_options: Default::default(), buffers: &[] },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(false),
            depth_compare: Some(wgpu::CompareFunction::Always),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState { count: SAMPLE_COUNT, ..Default::default() },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs_sky"),
            compilation_options: Default::default(),
            targets: &[Some(OUTPUT_FORMAT.into())],
        }),
        multiview_mask: None,
        cache: None,
    })
}
