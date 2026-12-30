//! A rotating cube in a `<Viewport3D>`, drawn with wgpu.
//!
//! `cargo run -p rustx-app --example viewport3d --features viewport3d`
//!
//! The page is built in Rust here so that the example needs no `app/`
//! folder; in a `.rsx` page it is `<Viewport3D id="cube" class="…" />`.

use rustx::viewport3d::{self, FORMAT, Frame, Gpu, USAGES, wgpu};
use rustx::{App, Config, Element};

const SHADER: &str = r#"
struct Uniforms { time: f32, aspect: f32, pad0: f32, pad1: f32 };
@group(0) @binding(0) var<uniform> u: Uniforms;

struct Out { @builtin(position) position: vec4f, @location(0) color: vec3f };

@vertex fn vs(@builtin(vertex_index) i: u32) -> Out {
    var corners = array<vec3f, 8>(
        vec3f(-1.0, -1.0, -1.0), vec3f(1.0, -1.0, -1.0), vec3f(1.0, 1.0, -1.0), vec3f(-1.0, 1.0, -1.0),
        vec3f(-1.0, -1.0, 1.0), vec3f(1.0, -1.0, 1.0), vec3f(1.0, 1.0, 1.0), vec3f(-1.0, 1.0, 1.0));
    var faces = array<u32, 36>(
        0u, 1u, 2u, 0u, 2u, 3u,  4u, 6u, 5u, 4u, 7u, 6u,  0u, 4u, 5u, 0u, 5u, 1u,
        3u, 2u, 6u, 3u, 6u, 7u,  0u, 3u, 7u, 0u, 7u, 4u,  1u, 5u, 6u, 1u, 6u, 2u);
    let v = corners[faces[i]];
    let a = u.time;
    let b = u.time * 0.7;
    let y = vec3f(v.x * cos(a) + v.z * sin(a), v.y, -v.x * sin(a) + v.z * cos(a));
    let r = vec3f(y.x, y.y * cos(b) - y.z * sin(b), y.y * sin(b) + y.z * cos(b));
    let z = r.z + 4.0;
    var out: Out;
    out.position = vec4f(r.x * 1.8 / u.aspect, r.y * 1.8, (z - 1.0) / 8.0 * z, z);
    let face = i / 6u;
    out.color = vec3f(0.25) + 0.75 * vec3f(f32(face & 1u), f32((face >> 1u) & 1u), f32(face >= 3u));
    return out;
}

@fragment fn fs(in: Out) -> @location(0) vec4f {
    return vec4f(in.color, 1.0);
}
"#;

/// What the cube is drawn with, made once the device is known.
struct Cube {
    pipeline: wgpu::RenderPipeline,
    uniforms: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    /// The texture shown, its depth buffer, and their size.
    target: Option<(wgpu::TextureView, wgpu::TextureView, u32, u32)>,
    started: std::time::Instant,
}

impl Cube {
    fn new(gpu: &Gpu) -> Self {
        let device = &gpu.device;
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("cube"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("cube uniforms"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniforms.as_entire_binding(),
            }],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: None,
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("cube"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &module,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &module,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(FORMAT.into())],
            }),
            primitive: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        Cube {
            pipeline,
            uniforms,
            bind_group,
            target: None,
            started: std::time::Instant::now(),
        }
    }

    fn draw(&mut self, gpu: &Gpu, frame: Frame) {
        let (width, height) = (frame.width.max(1), frame.height.max(1));
        if self
            .target
            .as_ref()
            .is_none_or(|t| (t.2, t.3) != (width, height))
        {
            let texture = |format, usage| {
                gpu.device.create_texture(&wgpu::TextureDescriptor {
                    label: None,
                    size: wgpu::Extent3d {
                        width,
                        height,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage,
                    view_formats: &[],
                })
            };
            let color = texture(FORMAT, USAGES);
            let depth = texture(
                wgpu::TextureFormat::Depth32Float,
                wgpu::TextureUsages::RENDER_ATTACHMENT,
            );
            let views = (
                color.create_view(&Default::default()),
                depth.create_view(&Default::default()),
            );
            viewport3d::register_texture("cube", color).expect("Rgba8Unorm with COPY_SRC");
            self.target = Some((views.0, views.1, width, height));
        }
        let (color, depth, _, _) = self.target.as_ref().unwrap();
        let time = self.started.elapsed().as_secs_f32();
        let values = [time, width as f32 / height as f32, 0.0, 0.0];
        let bytes: Vec<u8> = values.iter().flat_map(|v| v.to_ne_bytes()).collect();
        gpu.queue.write_buffer(&self.uniforms, 0, &bytes);
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("cube"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: color,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.08,
                            g: 0.09,
                            b: 0.12,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.bind_group, &[]);
            pass.draw(0..36, 0..1);
        }
        gpu.queue.submit([encoder.finish()]);
    }
}

fn page() -> Element {
    Element::tag("rx-viewport3d")
        .attribute("id", rustx::AttributeValue::Text("cube".into()))
        .attribute(
            "style",
            rustx::AttributeValue::Text("width: 100%; height: 100vh".into()),
        )
        .build()
}

fn main() -> Result<(), rustx::Error> {
    let mut cube: Option<Cube> = None;
    viewport3d::on_frame("cube", move |frame| {
        let Some(gpu) = viewport3d::gpu() else {
            return;
        };
        cube.get_or_insert_with(|| Cube::new(&gpu))
            .draw(&gpu, frame);
    });
    viewport3d::on_input("cube", |input| println!("{input:?}"));
    viewport3d::set_continuous("cube", true);
    let app = App::new(Config::new("Viewport3D").size(640, 480).mount("app", page))?;
    app.run()
}
