//! The scene owns its buffers. Camera motion only updates a uniform and submits draws.
use super::*;
use eframe::{
    egui_wgpu::RenderState,
    wgpu::{self as w, util::DeviceExt},
};
const FORMAT: w::TextureFormat = w::TextureFormat::Rgba8Unorm;
const DEPTH: w::TextureFormat = w::TextureFormat::Depth32Float;
struct Batch {
    color: Option<[u8; 3]>,
    layer: Layer,
    owner: Option<Id>,
    occurrence: usize,
    opacity: f64,
    center: V,
    range: std::ops::Range<u32>,
}
pub(super) struct Renderer {
    state: RenderState,
    pipeline: w::RenderPipeline,
    vertices: w::Buffer,
    batches: Vec<Batch>,
    uniform: w::Buffer,
    group: w::BindGroup,
    color: w::TextureView,
    depth: w::TextureView,
    pub id: egui::TextureId,
    extent: f64,
}
impl Drop for Renderer {
    fn drop(&mut self) {
        self.state.renderer.write().free_texture(&self.id)
    }
}
impl Renderer {
    pub fn adapter_name(&self) -> String {
        let info = self.state.adapter.get_info();
        let kind = match info.device_type {
            w::DeviceType::Cpu => "Software",
            w::DeviceType::Other => "Adapter",
            _ => "GPU",
        };
        format!("{kind} · {} · {:?}", info.name, info.backend)
    }
    pub fn new(
        state: &RenderState,
        size: [usize; 2],
        surfaces: &[Surface],
        center: V,
    ) -> Option<Self> {
        let device = &state.device;
        let count = surfaces.iter().map(|s| s.triangles.len()).sum::<usize>() * 3;
        if count == 0 || count as u64 * 12 > device.limits().max_buffer_size {
            return None;
        }
        if std::env::var_os("COPPERFOLD_3D_TRACE").is_some() {
            eprintln!("3D upload and targets · {size:?} · {count} vertices");
        }
        let mut vertices = Vec::with_capacity(count);
        let mut extent = 1.0f64;
        let mut batches = Vec::new();
        for s in surfaces {
            let start = vertices.len() as u32;
            for &v in s.triangles.iter().flatten() {
                let d = sub(v, center);
                extent = extent.max(dot(d, d));
                vertices.push(v.map(|x| x as f32));
            }
            batches.push(Batch {
                color: s.color,
                range: start..vertices.len() as u32,
                owner: s.owner,
                occurrence: s.occurrence,
                opacity: s.opacity,
                center: if s.opacity < 1. && !s.triangles.is_empty() {
                    let [lo, hi] =
                        eda_engine::mechanical::bounds(s.triangles.iter().flatten().copied());
                    std::array::from_fn(|i| (lo[i] + hi[i]) * 0.5)
                } else {
                    center
                },
                layer: s.layer,
            });
        }
        let vertices = device.create_buffer_init(&w::util::BufferInitDescriptor {
            label: Some("PCB triangles"),
            contents: bytemuck::cast_slice(&vertices),
            usage: w::BufferUsages::VERTEX,
        });
        let uniform = device.create_buffer(&w::BufferDescriptor {
            label: Some("PCB camera"),
            size: 80,
            usage: w::BufferUsages::UNIFORM | w::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let module = device.create_shader_module(w::ShaderModuleDescriptor {
            label: Some("PCB projection"),
            source: w::ShaderSource::Wgsl(include_str!("scene.wgsl").into()),
        });
        let pipeline = device.create_render_pipeline(&w::RenderPipelineDescriptor {
            label: Some("PCB 3D"),
            layout: None,
            vertex: w::VertexState {
                module: &module,
                entry_point: Some("vertex"),
                buffers: &[Some(w::VertexBufferLayout {
                    array_stride: 12,
                    step_mode: w::VertexStepMode::Vertex,
                    attributes: &w::vertex_attr_array![0=>Float32x3],
                })],
                compilation_options: Default::default(),
            },
            primitive: Default::default(),
            depth_stencil: Some(w::DepthStencilState {
                format: DEPTH,
                depth_write_enabled: Some(true),
                depth_compare: Some(w::CompareFunction::Greater),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            fragment: Some(w::FragmentState {
                module: &module,
                entry_point: Some("shade"),
                targets: &[Some(w::ColorTargetState {
                    format: FORMAT,
                    blend: Some(w::BlendState::ALPHA_BLENDING),
                    write_mask: w::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            multiview_mask: None,
            cache: None,
        });
        let group = device.create_bind_group(&w::BindGroupDescriptor {
            label: Some("PCB camera"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[w::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            }],
        });
        let view = |format, usage| {
            device
                .create_texture(&w::TextureDescriptor {
                    label: Some("PCB viewport"),
                    size: w::Extent3d {
                        width: size[0] as u32,
                        height: size[1] as u32,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: w::TextureDimension::D2,
                    format,
                    usage: w::TextureUsages::RENDER_ATTACHMENT | usage,
                    view_formats: &[],
                })
                .create_view(&Default::default())
        };
        let color = view(FORMAT, w::TextureUsages::TEXTURE_BINDING);
        let depth = view(DEPTH, w::TextureUsages::empty());
        let id =
            state
                .renderer
                .write()
                .register_native_texture(device, &color, w::FilterMode::Linear);
        Some(Self {
            state: state.clone(),
            pipeline,
            vertices,
            batches,
            uniform,
            group,
            color,
            depth,
            id,
            extent: extent.sqrt(),
        })
    }
    pub fn draw(&self, size: [usize; 2], camera: Camera, t: Transform) {
        let [w, h] = size.map(|v| v as f64);
        let row = |[x, y, z]: V, a| [x, y, z, a].map(|v| v as f32);
        let u = [
            row(t.center, t.lens),
            row(t.right, 0.),
            row(t.up, 0.),
            row(
                t.front,
                0.49 * (1. / self.extent - t.lens).max(0.01 / self.extent),
            ),
            [
                2. * t.scale / w,
                2. * t.scale / h,
                2. * t.origin[0] / w - 1.,
                1. - 2. * t.origin[1] / h,
            ]
            .map(|v| v as f32),
        ];
        self.state
            .queue
            .write_buffer(&self.uniform, 0, bytemuck::cast_slice(&u));
        let mut encoder = self
            .state
            .device
            .create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&w::RenderPassDescriptor {
                label: Some("Mechanical"),
                color_attachments: &[Some(w::RenderPassColorAttachment {
                    view: &self.color,
                    resolve_target: None,
                    depth_slice: None,
                    ops: w::Operations {
                        load: w::LoadOp::Clear(w::Color {
                            r: 25. / 255.,
                            g: 34. / 255.,
                            b: 47. / 255.,
                            a: 1.,
                        }),
                        store: w::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(w::RenderPassDepthStencilAttachment {
                    view: &self.depth,
                    depth_ops: Some(w::Operations {
                        load: w::LoadOp::Clear(0.),
                        store: w::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.group, &[]);
            pass.set_vertex_buffer(0, self.vertices.slice(..));
            // Draw opaque geometry first. Blend translucent meshes back to front.
            let mut sorted = self
                .batches
                .iter()
                .filter(|b| b.opacity > 0.)
                .collect::<Vec<_>>();
            sorted.sort_by(|a, b| {
                (a.opacity < 1.)
                    .cmp(&(b.opacity < 1.))
                    .then_with(|| dot(a.center, t.front).total_cmp(&dot(b.center, t.front)))
            });
            for batch in sorted {
                if camera.show[batch.layer as usize] && !batch.range.is_empty() {
                    let material = if batch.owner.is_some()
                        && batch.owner == camera.selected
                        && camera.occurrence.is_none_or(|i| i == batch.occurrence)
                    {
                        5
                    } else {
                        batch.layer as u32
                    };
                    let alpha = (batch.opacity * 65535.).round().max(1.) as u32;
                    // A high byte of 128..254 identifies diffuse RGB plus
                    // opacity. Reserve 255 so the draw range cannot wrap.
                    let instance = if let Some([r, g, b]) = batch.color
                        && material != 5
                    {
                        u32::from_le_bytes([
                            r,
                            g,
                            b,
                            128 + (batch.opacity * 126.).round().max(1.) as u8,
                        ])
                    } else {
                        material | (alpha << 3)
                    };
                    pass.draw(batch.range.clone(), instance..instance + 1);
                }
            }
        }
        self.state.queue.submit([encoder.finish()]);
    }
}
