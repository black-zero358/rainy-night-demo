use crate::{
    Player, Scene,
    assets::{self, Vertex},
    player::Item,
    scene::Frame,
    world::{Instance, Lists, World},
};
use std::{cell::RefCell, ops::Range};
use wgpu::{
    self as gpu,
    util::{BufferInitDescriptor, DeviceExt, TextureDataOrder},
};

pub type Result<T> = std::result::Result<T, String>;
pub const FORMAT: gpu::TextureFormat = gpu::TextureFormat::Rgba8Unorm;
const DEPTH: gpu::TextureFormat = gpu::TextureFormat::Depth24Plus;
pub struct Gpu {
    pub device: gpu::Device,
    pub queue: gpu::Queue,
    pub adapter: gpu::Adapter,
}

impl Gpu {
    pub async fn new(instance: &gpu::Instance, surface: Option<&gpu::Surface<'_>>) -> Result<Self> {
        let adapter = instance
            .request_adapter(&gpu::RequestAdapterOptions {
                power_preference: gpu::PowerPreference::HighPerformance,
                compatible_surface: surface,
                force_fallback_adapter: false,
            })
            .await
            .map_err(|e| format!("Graphics adapter: {e}"))?;
        let limits = gpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits());
        let (device, queue) = adapter
            .request_device(&gpu::DeviceDescriptor {
                label: Some("Rainy Night"),
                required_limits: limits,
                ..Default::default()
            })
            .await
            .map_err(|e| format!("Graphics device: {e}"))?;
        Ok(Self {
            adapter,
            device,
            queue,
        })
    }

    pub fn surface_config(
        &self,
        surface: &gpu::Surface<'_>,
        width: u32,
        height: u32,
    ) -> Result<gpu::SurfaceConfiguration> {
        let mut config = surface
            .get_default_config(&self.adapter, width.max(1), height.max(1))
            .ok_or("This GPU cannot present to the selected display")?;
        let caps = surface.get_capabilities(&self.adapter);
        if let Some(format) = caps.formats.iter().find(|f| !f.is_srgb()) {
            config.format = *format;
        }
        config.present_mode = gpu::PresentMode::Fifo;
        Ok(config)
    }

    pub fn label(&self) -> String {
        let info = self.adapter.get_info();
        format!("{:?}  {}", info.backend, info.name)
    }
}

pub fn offscreen(
    device: &gpu::Device,
    w: u32,
    h: u32,
    format: gpu::TextureFormat,
    name: &str,
) -> gpu::Texture {
    let usage = if format == DEPTH {
        gpu::TextureUsages::RENDER_ATTACHMENT | gpu::TextureUsages::TEXTURE_BINDING
    } else {
        gpu::TextureUsages::RENDER_ATTACHMENT
            | gpu::TextureUsages::TEXTURE_BINDING
            | gpu::TextureUsages::COPY_SRC
    };
    device.create_texture(&gpu::TextureDescriptor {
        label: Some(name),
        size: gpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: gpu::TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    })
}

pub(crate) fn asset(g: &Gpu, bytes: &[u8], name: &str) -> Result<gpu::TextureView> {
    let image = image::load_from_memory(bytes)
        .map_err(|e| format!("Texture {name}: {e}"))?
        .into_rgba8();
    let (width, height) = image.dimensions();
    Ok(g.device
        .create_texture_with_data(
            &g.queue,
            &gpu::TextureDescriptor {
                label: Some(name),
                size: gpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: gpu::TextureDimension::D2,
                format: FORMAT,
                usage: gpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            },
            TextureDataOrder::LayerMajor,
            &image,
        )
        .create_view(&Default::default()))
}

#[derive(Default, Clone, Copy, PartialEq, Debug)]
pub enum Quality {
    Economy,
    Balanced,
    #[default]
    High,
    Ultra,
}
fn attachment(view: &gpu::TextureView) -> Option<gpu::RenderPassColorAttachment<'_>> {
    Some(gpu::RenderPassColorAttachment {
        view,
        depth_slice: None,
        resolve_target: None,
        ops: gpu::Operations {
            load: gpu::LoadOp::Clear(gpu::Color::TRANSPARENT),
            store: gpu::StoreOp::Store,
        },
    })
}
const HDR: gpu::TextureFormat = gpu::TextureFormat::Rgba16Float;
const STRIDE: u32 = 256;
const SLOTS: usize = 9;
#[derive(Clone, Copy)]
struct Options {
    shadow: u32,
    steps: u32,
    reduction: u32,
    mirror: u32,
}
impl Quality {
    fn options(self) -> Options {
        let (shadow, steps, reduction, mirror) = match self {
            Self::Economy => (512, 6, 5, 0),
            Self::Balanced => (768, 10, 4, 4),
            Self::High => (1024, 16, 3, 3),
            Self::Ultra => (1536, 32, 2, 2),
        };
        Options {
            shadow,
            steps,
            reduction,
            mirror,
        }
    }
}
fn depth(view: &gpu::TextureView) -> gpu::RenderPassDepthStencilAttachment<'_> {
    gpu::RenderPassDepthStencilAttachment {
        view,
        depth_ops: Some(gpu::Operations {
            load: gpu::LoadOp::Clear(1.),
            store: gpu::StoreOp::Store,
        }),
        stencil_ops: None,
    }
}
enum Resource {
    Frame,
    Mode,
    Linear,
    Compare,
    Image,
    Pages,
    Shadow,
}
use Resource::{Compare, Image, Linear, Pages, Shadow};
fn layout(dev: &gpu::Device, name: &str, types: &[Resource]) -> gpu::BindGroupLayout {
    use gpu::{
        BindingType as T, SamplerBindingType as F, TextureSampleType as S,
        TextureViewDimension as D,
    };
    let entries = types
        .iter()
        .enumerate()
        .map(|(i, t)| gpu::BindGroupLayoutEntry {
            binding: i as u32,
            count: None,
            visibility: gpu::ShaderStages::VERTEX_FRAGMENT,
            ty: match t {
                Resource::Frame | Resource::Mode => T::Buffer {
                    ty: gpu::BufferBindingType::Uniform,
                    has_dynamic_offset: matches!(t, Resource::Mode),
                    min_binding_size: None,
                },
                Linear => T::Sampler(F::Filtering),
                Compare => T::Sampler(F::Comparison),
                Image | Pages | Shadow => T::Texture {
                    sample_type: if matches!(t, Shadow) {
                        S::Depth
                    } else {
                        S::Float { filterable: true }
                    },
                    view_dimension: if matches!(t, Pages) {
                        D::D2Array
                    } else {
                        D::D2
                    },
                    multisampled: false,
                },
            },
        })
        .collect::<Vec<_>>();
    dev.create_bind_group_layout(&gpu::BindGroupLayoutDescriptor {
        label: Some(name),
        entries: &entries,
    })
}
use gpu::BindingResource::{Sampler as S, TextureView as T};
fn bind(
    dev: &gpu::Device,
    layout: &gpu::BindGroupLayout,
    resources: &[gpu::BindingResource<'_>],
) -> gpu::BindGroup {
    let entries = resources
        .iter()
        .enumerate()
        .map(|(i, r)| gpu::BindGroupEntry {
            binding: i as u32,
            resource: r.clone(),
        })
        .collect::<Vec<_>>();
    dev.create_bind_group(&gpu::BindGroupDescriptor {
        label: None,
        layout,
        entries: &entries,
    })
}

#[derive(Clone, Copy, PartialEq)]
enum Pass {
    Pre,
    Opaque,
    Contact,
    Casters,
    Surface,
    Water,
    Wire,
    Weather,
    Sky,
    Post,
    Overlay,
}
struct Pipelines {
    pre: gpu::RenderPipeline,
    contact: gpu::RenderPipeline,
    shadow: gpu::RenderPipeline,
    reflected: gpu::RenderPipeline,
    street: gpu::RenderPipeline,
    water: gpu::RenderPipeline,
    wire: gpu::RenderPipeline,
    sky: gpu::RenderPipeline,
    weather: gpu::RenderPipeline,
    mist: gpu::RenderPipeline,
    glow: gpu::RenderPipeline,
    horizontal: gpu::RenderPipeline,
    vertical: gpu::RenderPipeline,
    finish: gpu::RenderPipeline,
    overlay: gpu::RenderPipeline,
}
struct Layouts {
    camera: gpu::BindGroupLayout,
    material: gpu::BindGroupLayout,
    light: gpu::BindGroupLayout,
    air: gpu::BindGroupLayout,
    image: gpu::BindGroupLayout,
    post: gpu::BindGroupLayout,
}
impl Layouts {
    fn new(d: &gpu::Device) -> Self {
        Self {
            camera: layout(d, "View", &[Resource::Frame, Resource::Mode]),
            material: layout(d, "PBR library", &[Linear, Pages, Pages, Image]),
            light: layout(
                d,
                "Projectors and reflections",
                &[Compare, Shadow, Linear, Image, Image],
            ),
            air: layout(d, "Scattering", &[Compare, Shadow, Linear, Image]),
            image: layout(d, "Single image", &[Linear, Image]),
            post: layout(d, "Postprocessing", &[Linear, Image, Image, Image]),
        }
    }
}
impl Pipelines {
    fn new(dev: &gpu::Device, layouts: &Layouts, format: gpu::TextureFormat) -> Self {
        let vertex_attrs = gpu::vertex_attr_array![0=>Float32x3,1=>Snorm8x4,2=>Float32x2];
        let object_attrs =
            gpu::vertex_attr_array![3=>Float32x4,4=>Float32x4,5=>Float32x4,6=>Float32x4];
        let ui_attrs = gpu::vertex_attr_array![0=>Float32x4,1=>Float32x4,2=>Float32x4];
        let buffers = &[
            gpu::VertexBufferLayout {
                array_stride: size_of::<Vertex>() as u64,
                step_mode: gpu::VertexStepMode::Vertex,
                attributes: &vertex_attrs,
            },
            gpu::VertexBufferLayout {
                array_stride: size_of::<Instance>() as u64,
                step_mode: gpu::VertexStepMode::Instance,
                attributes: &object_attrs,
            },
        ];
        let ui = &[gpu::VertexBufferLayout {
            array_stride: size_of::<Item>() as u64,
            step_mode: gpu::VertexStepMode::Instance,
            attributes: &ui_attrs,
        }];
        macro_rules! wgsl {
            ($file:literal) => {{
                #[cfg(feature = "console")]
                let source = std::fs::read_to_string(concat!("shaders/", $file, ".wgsl")).ok();
                #[cfg(not(feature = "console"))]
                let source: Option<String> = None;
                source.unwrap_or_else(|| {
                    include_str!(concat!("../shaders/", $file, ".wgsl")).to_owned()
                })
            }};
        }
        let common = wgsl!("common");
        let module = |name, s: String| {
            dev.create_shader_module(gpu::ShaderModuleDescriptor {
                label: Some(name),
                source: gpu::ShaderSource::Wgsl(format!("{common}\n{s}").into()),
            })
        };
        let street = module("Street", wgsl!("street"));
        let air = module("Air", wgsl!("air"));
        let rain = module("Rain", wgsl!("rain"));
        let finish = module("Film", wgsl!("film"));
        let interface = module("HUD", wgsl!("interface"));
        let make = |module: &gpu::ShaderModule,
                    vert: &str,
                    frag: &str,
                    pass: Pass,
                    target: gpu::TextureFormat,
                    extra: &[&gpu::BindGroupLayout]| {
            let mut groups = vec![&layouts.camera];
            groups.extend(extra);
            let pipe_layout = dev.create_pipeline_layout(&gpu::PipelineLayoutDescriptor {
                label: Some(frag),
                bind_group_layouts: &groups,
                push_constant_ranges: &[],
            });
            let blend = match pass {
                Pass::Overlay => Some(gpu::BlendState::ALPHA_BLENDING),
                Pass::Water => Some(gpu::BlendState {
                    color: gpu::BlendComponent::OVER,
                    alpha: gpu::BlendComponent {
                        src_factor: gpu::BlendFactor::Zero,
                        dst_factor: gpu::BlendFactor::One,
                        operation: gpu::BlendOperation::Add,
                    },
                }),
                Pass::Contact => Some(gpu::BlendState {
                    color: gpu::BlendComponent {
                        src_factor: gpu::BlendFactor::One,
                        dst_factor: gpu::BlendFactor::One,
                        operation: gpu::BlendOperation::Max,
                    },
                    alpha: gpu::BlendComponent {
                        src_factor: gpu::BlendFactor::One,
                        dst_factor: gpu::BlendFactor::One,
                        operation: gpu::BlendOperation::Max,
                    },
                }),
                Pass::Weather => Some(gpu::BlendState {
                    color: gpu::BlendComponent {
                        src_factor: gpu::BlendFactor::One,
                        dst_factor: gpu::BlendFactor::One,
                        operation: gpu::BlendOperation::Add,
                    },
                    alpha: gpu::BlendComponent {
                        src_factor: gpu::BlendFactor::Zero,
                        dst_factor: gpu::BlendFactor::One,
                        operation: gpu::BlendOperation::Add,
                    },
                }),
                _ => None,
            };
            let targets = [Some(gpu::ColorTargetState {
                format: target,
                blend,
                write_mask: gpu::ColorWrites::ALL,
            })];
            dev.create_render_pipeline(&gpu::RenderPipelineDescriptor {
                label: Some(frag),
                layout: Some(&pipe_layout),
                vertex: gpu::VertexState {
                    module,
                    entry_point: Some(vert),
                    compilation_options: Default::default(),
                    buffers: match pass {
                        Pass::Pre
                        | Pass::Opaque
                        | Pass::Contact
                        | Pass::Casters
                        | Pass::Surface
                        | Pass::Water
                        | Pass::Wire => buffers,
                        Pass::Overlay => ui,
                        _ => &[],
                    },
                },
                primitive: gpu::PrimitiveState {
                    topology: if pass == Pass::Wire {
                        gpu::PrimitiveTopology::LineList
                    } else {
                        gpu::PrimitiveTopology::TriangleList
                    },
                    ..Default::default()
                },
                depth_stencil: (!matches!(pass, Pass::Contact | Pass::Overlay | Pass::Post))
                    .then_some(gpu::DepthStencilState {
                        format: DEPTH,
                        depth_write_enabled: matches!(
                            pass,
                            Pass::Surface | Pass::Casters | Pass::Pre
                        ),
                        depth_compare: if pass == Pass::Opaque {
                            gpu::CompareFunction::Equal
                        } else {
                            gpu::CompareFunction::LessEqual
                        },
                        stencil: Default::default(),
                        bias: if pass == Pass::Casters {
                            gpu::DepthBiasState {
                                constant: 1,
                                slope_scale: 1.1,
                                clamp: 0.,
                            }
                        } else {
                            Default::default()
                        },
                    }),
                multisample: Default::default(),
                fragment: Some(gpu::FragmentState {
                    module,
                    entry_point: Some(frag),
                    compilation_options: Default::default(),
                    targets: if matches!(pass, Pass::Casters | Pass::Pre) {
                        &[]
                    } else {
                        &targets
                    },
                }),
                multiview: None,
                cache: None,
            })
        };
        let m = &layouts.material;
        let l = &layouts.light;
        Self {
            contact: make(&street, "world", "contact", Pass::Contact, FORMAT, &[m]),
            shadow: make(&street, "world", "occluder", Pass::Casters, HDR, &[m]),
            reflected: make(&street, "world", "reflect_scene", Pass::Surface, HDR, &[m]),
            pre: make(&street, "world", "depth_only", Pass::Pre, HDR, &[m]),
            street: make(&street, "world", "shade", Pass::Opaque, HDR, &[m, l]),
            water: make(&street, "world", "water_surface", Pass::Water, HDR, &[m, l]),
            wire: make(&street, "wire_world", "edges", Pass::Wire, HDR, &[m]),
            sky: make(&street, "fullscreen", "sky", Pass::Sky, HDR, &[]),
            weather: make(&rain, "drop", "rainfall", Pass::Weather, HDR, &[l]),
            mist: make(
                &air,
                "mist_vertex",
                "scatter",
                Pass::Post,
                HDR,
                &[&layouts.air],
            ),
            glow: make(
                &finish,
                "fullscreen",
                "bright",
                Pass::Post,
                HDR,
                &[&layouts.image],
            ),
            horizontal: make(
                &finish,
                "fullscreen",
                "horizontal",
                Pass::Post,
                HDR,
                &[&layouts.image],
            ),
            vertical: make(
                &finish,
                "fullscreen",
                "vertical",
                Pass::Post,
                HDR,
                &[&layouts.image],
            ),
            finish: make(
                &finish,
                "fullscreen",
                "develop",
                Pass::Post,
                format,
                &[&layouts.post],
            ),
            overlay: make(
                &interface,
                "ui_vertex",
                "ui_fragment",
                Pass::Overlay,
                format,
                &[&layouts.image],
            ),
        }
    }
}
struct Targets {
    size: (u32, u32),
    scene: gpu::TextureView,
    depth: gpu::TextureView,
    mirror: gpu::TextureView,
    mirror_z: gpu::TextureView,
    mist: gpu::TextureView,
    a: gpu::TextureView,
    b: gpu::TextureView,
    light: gpu::BindGroup,
    air: gpu::BindGroup,
    post: gpu::BindGroup,
    sample_scene: gpu::BindGroup,
    sample_a: gpu::BindGroup,
    sample_b: gpu::BindGroup,
}
impl Targets {
    fn new(dev: &gpu::Device, r: &Renderer, w: u32, h: u32) -> Self {
        let l = &r.layouts;
        let view = |n: u32, fmt, name| {
            let w = w.div_ceil(n);
            let h = h.div_ceil(n);
            offscreen(dev, w, h, fmt, name).create_view(&Default::default())
        };
        let scene = view(1, HDR, "Radiance");
        let depth = view(1, DEPTH, "Street Z");
        let mist = view(r.opts.reduction, HDR, "In-scattering");
        let a = view(4, HDR, "Halation A");
        let b = view(4, HDR, "Halation B");
        let ratio = if r.opts.mirror == 0 {
            w.max(h)
        } else {
            r.opts.mirror
        };
        let mirror = view(ratio, HDR, "Specular environment");
        let mirror_z = view(ratio, DEPTH, "Reflected Z");
        let proj = |layout, tex| {
            bind(
                dev,
                layout,
                &[S(&r.compare), T(&r.shadow), S(&r.linear), T(tex)],
            )
        };
        let image = |tex| bind(dev, &l.image, &[S(&r.linear), T(tex)]);
        Self {
            size: (w, h),
            light: bind(
                dev,
                &l.light,
                &[
                    S(&r.compare),
                    T(&r.shadow),
                    S(&r.linear),
                    T(&mirror),
                    T(&r.contact),
                ],
            ),
            air: proj(&l.air, &scene),
            post: bind(dev, &l.post, &[S(&r.linear), T(&scene), T(&mist), T(&a)]),
            sample_scene: image(&scene),
            sample_a: image(&a),
            sample_b: image(&b),
            scene,
            depth,
            mirror,
            mirror_z,
            mist,
            a,
            b,
        }
    }
}
struct Draw {
    index: Range<u32>,
    start: u64,
    count: u32,
}
struct Scratch {
    lists: Lists,
    flat: Vec<Instance>,
    calls: [Vec<Draw>; 6],
    targets: Option<Targets>,
}
pub struct Renderer {
    layouts: Layouts,
    pipe: Pipelines,
    opts: Options,
    srgb: bool,
    linear: gpu::Sampler,
    compare: gpu::Sampler,
    shadow: gpu::TextureView,
    contact: gpu::TextureView,
    uniforms: gpu::Buffer,
    view: gpu::BindGroup,
    material: gpu::BindGroup,
    vertex: gpu::Buffer,
    index: gpu::Buffer,
    lines: gpu::Buffer,
    instances: gpu::Buffer,
    world: World,
    items: gpu::Buffer,
    glyphs: gpu::BindGroup,
    scratch: RefCell<Scratch>,
}
impl Renderer {
    pub fn new(g: &Gpu, format: gpu::TextureFormat, quality: Quality) -> Result<Self> {
        let dev = &g.device;
        let opts = quality.options();
        let layouts = Layouts::new(dev);
        let pipe = Pipelines::new(dev, &layouts, format);
        let (models, maps) = assets::load(g, quality == Quality::Economy)?;
        let linear = dev.create_sampler(&gpu::SamplerDescriptor {
            mag_filter: gpu::FilterMode::Linear,
            min_filter: gpu::FilterMode::Linear,
            ..Default::default()
        });
        let cmp = gpu::SamplerDescriptor {
            compare: Some(gpu::CompareFunction::LessEqual),
            mag_filter: gpu::FilterMode::Linear,
            min_filter: gpu::FilterMode::Linear,
            ..Default::default()
        };
        let compare = dev.create_sampler(&cmp);
        let repeat = dev.create_sampler(&gpu::SamplerDescriptor {
            address_mode_u: gpu::AddressMode::Repeat,
            address_mode_v: gpu::AddressMode::Repeat,
            mag_filter: gpu::FilterMode::Linear,
            min_filter: gpu::FilterMode::Linear,
            mipmap_filter: gpu::FilterMode::Linear,
            anisotropy_clamp: if opts.steps > 10 { 4 } else { 1 },
            ..Default::default()
        });
        let shadow = offscreen(
            dev,
            opts.shadow * 2,
            opts.shadow * 2,
            DEPTH,
            "Light depth atlas",
        )
        .create_view(&Default::default());
        let radius = opts.shadow * 2;
        let contact = offscreen(dev, radius, radius, FORMAT, "Litter contact shadows")
            .create_view(&Default::default());
        let material = bind(
            dev,
            &layouts.material,
            &[
                S(&repeat),
                T(&maps.base),
                T(&maps.normal),
                T(&maps.transmission),
            ],
        );
        let buffer = |label, usage, contents: &[u8]| {
            dev.create_buffer_init(&BufferInitDescriptor {
                label: Some(label),
                contents,
                usage,
            })
        };
        use gpu::BufferUsages as U;
        let uniforms = buffer("Scene", U::UNIFORM | U::COPY_DST, &[0; size_of::<Frame>()]);
        let mut offsets = vec![0u8; SLOTS * STRIDE as usize];
        for i in 0..SLOTS {
            offsets[i * STRIDE as usize] = i as u8;
        }
        let pass = buffer("Projection index", U::UNIFORM, &offsets);
        let view = bind(
            dev,
            &layouts.camera,
            &[
                uniforms.as_entire_binding(),
                gpu::BindingResource::Buffer(gpu::BufferBinding {
                    buffer: &pass,
                    offset: 0,
                    size: gpu::BufferSize::new(16),
                }),
            ],
        );
        let glyphs = bind(
            dev,
            &layouts.image,
            &[
                S(&linear),
                T(&asset(
                    g,
                    include_bytes!("../assets/interface.png"),
                    "Control labels",
                )?),
            ],
        );
        let mut world = World::new(models);
        let vertices = std::mem::take(&mut world.models.vertices);
        let indices = std::mem::take(&mut world.models.indices);
        let vertex = buffer("Mesh vertices", U::VERTEX, bytemuck::cast_slice(&vertices));
        let index = buffer("Triangles", U::INDEX, bytemuck::cast_slice(&indices));
        let edges = indices
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|i| [i[0], i[1], i[1], i[2], i[2], i[0]])
            .collect::<Vec<_>>();
        let lines = buffer("Mesh edges", U::INDEX, bytemuck::cast_slice(&edges));
        let dynamic = |name, n| {
            dev.create_buffer(&gpu::BufferDescriptor {
                label: Some(name),
                size: n as u64,
                usage: U::VERTEX | U::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let instances = dynamic("Culled instances", world.size() * 5 * size_of::<Instance>());
        let items = dynamic("UI", size_of::<Item>() * 256);
        let lists = Lists::new(world.models.shapes.len());
        #[cfg(feature = "console")]
        println!(
            "{} objects | {} mesh variants | {} source triangles",
            world.size(),
            world.models.shapes.len(),
            indices.len() / 3
        );
        Ok(Self {
            layouts,
            pipe,
            opts,
            srgb: format.is_srgb(),
            linear,
            compare,
            shadow,
            contact,
            uniforms,
            view,
            material,
            vertex,
            index,
            lines,
            instances,
            world,
            items,
            glyphs,
            scratch: RefCell::new(Scratch {
                lists,
                flat: Vec::new(),
                calls: Default::default(),
                targets: None,
            }),
        })
    }
    pub fn draw(&self, g: &Gpu, view: &gpu::TextureView, width: u32, height: u32, scene: &Scene) {
        self.compose(g, view, [width, height], 1., scene, &[]);
    }
    pub fn present(
        &self,
        g: &Gpu,
        view: &gpu::TextureView,
        width: u32,
        height: u32,
        player: &Player,
    ) {
        self.compose(
            g,
            view,
            [width, height],
            player.render_scale,
            &player.scene,
            &player.controls(),
        );
    }
    fn meshes(&self, pass: &mut gpu::RenderPass<'_>, commands: &[Draw], wire: bool) {
        pass.set_vertex_buffer(0, self.vertex.slice(..));
        pass.set_index_buffer(
            if wire {
                self.lines.slice(..)
            } else {
                self.index.slice(..)
            },
            gpu::IndexFormat::Uint32,
        );
        for c in commands {
            pass.set_vertex_buffer(1, self.instances.slice(c.start..));
            let range = if wire {
                c.index.start * 2..c.index.end * 2
            } else {
                c.index.clone()
            };
            pass.draw_indexed(range, 0, 0..c.count);
        }
    }
    fn compose(
        &self,
        g: &Gpu,
        view: &gpu::TextureView,
        size: [u32; 2],
        scale: f32,
        scene: &Scene,
        controls: &[Item],
    ) {
        let [width, height] = size.map(|n| ((n as f32 * scale).round() as u32).max(1));
        let mut state = self.scratch.borrow_mut();
        let Scratch {
            lists,
            flat,
            calls,
            targets,
        } = &mut *state;
        if targets.as_ref().is_none_or(|t| t.size != (width, height)) {
            *targets = Some(Targets::new(&g.device, self, width, height));
        }
        let t = targets.as_ref().unwrap();
        // Retain native-resolution controls and the original camera aspect.
        let f = scene.frame(size[0], size[1], self.srgb, self.opts.steps);
        self.world.collect(&f, scale, lists);
        flat.clear();
        let shapes = &self.world.models.shapes;
        for (group, cmds) in calls.iter_mut().enumerate() {
            cmds.clear();
            for (slot, shape) in shapes.iter().enumerate() {
                let objects = &lists.groups[group * shapes.len() + slot];
                if !objects.is_empty() {
                    cmds.push(Draw {
                        index: shape.indices.clone(),
                        start: (flat.len() * size_of::<Instance>()) as u64,
                        count: objects.len() as u32,
                    });
                    flat.extend_from_slice(objects);
                }
            }
        }
        g.queue
            .write_buffer(&self.uniforms, 0, bytemuck::bytes_of(&f));
        if !flat.is_empty() {
            g.queue
                .write_buffer(&self.instances, 0, bytemuck::cast_slice(flat));
        }
        let mut encoder = g
            .device
            .create_command_encoder(&gpu::CommandEncoderDescriptor {
                label: Some("Rainy Night II"),
            });
        let pipes = &self.pipe;
        {
            let mut rp = encoder.begin_render_pass(&gpu::RenderPassDescriptor {
                label: Some("Leaf occlusion on wet paving"),
                color_attachments: &[attachment(&self.contact)],
                ..Default::default()
            });
            rp.set_pipeline(&pipes.contact);
            rp.set_bind_group(1, &self.material, &[]);
            for i in 6..if scene.day { 8 } else { 9 } {
                rp.set_bind_group(0, &self.view, &[i * STRIDE]);
                self.meshes(&mut rp, &calls[4], false);
            }
        }
        {
            let mut rp = encoder.begin_render_pass(&gpu::RenderPassDescriptor {
                label: Some("Headlight / sunlight visibility"),
                depth_stencil_attachment: Some(depth(&self.shadow)),
                ..Default::default()
            });
            rp.set_pipeline(&pipes.shadow);
            rp.set_bind_group(1, &self.material, &[]);
            let size = self.opts.shadow as f32;
            for i in 0..if scene.day { 1 } else { 4 } {
                if calls[2 + i / 2].is_empty() {
                    continue;
                }
                if !scene.day {
                    rp.set_viewport(
                        (i % 2) as f32 * size,
                        (i / 2) as f32 * size,
                        size,
                        size,
                        0.,
                        1.,
                    );
                }
                rp.set_bind_group(0, &self.view, &[(i as u32 + 2) * STRIDE]);
                self.meshes(&mut rp, &calls[2 + i / 2], false);
            }
        }
        if self.opts.mirror > 0 && scene.debug == 0 && scene.wet > 0.01 {
            let mut rp = encoder.begin_render_pass(&gpu::RenderPassDescriptor {
                label: Some("Planar reflection"),
                color_attachments: &[attachment(&t.mirror)],
                depth_stencil_attachment: Some(depth(&t.mirror_z)),
                ..Default::default()
            });
            rp.set_bind_group(0, &self.view, &[STRIDE]);
            rp.set_pipeline(&pipes.sky);
            rp.draw(0..3, 0..1);
            rp.set_pipeline(&pipes.reflected);
            rp.set_bind_group(1, &self.material, &[]);
            self.meshes(&mut rp, &calls[1], false);
        }
        {
            let mut rp = encoder.begin_render_pass(&gpu::RenderPassDescriptor {
                label: Some("Prepass"),
                depth_stencil_attachment: Some(depth(&t.depth)),
                ..Default::default()
            });
            rp.set_pipeline(&pipes.pre);
            rp.set_bind_group(0, &self.view, &[0]);
            rp.set_bind_group(1, &self.material, &[]);
            self.meshes(&mut rp, &calls[0], false);
        }
        {
            let mut z = depth(&t.depth);
            z.depth_ops.as_mut().unwrap().load = gpu::LoadOp::Load;
            let mut rp = encoder.begin_render_pass(&gpu::RenderPassDescriptor {
                label: Some("Street, vehicles, water and foliage"),
                color_attachments: &[attachment(&t.scene)],
                depth_stencil_attachment: Some(z),
                ..Default::default()
            });
            rp.set_bind_group(0, &self.view, &[0]);
            rp.set_pipeline(&pipes.street);
            rp.set_bind_group(1, &self.material, &[]);
            rp.set_bind_group(2, &t.light, &[]);
            self.meshes(&mut rp, &calls[0], false);
            if !calls[5].is_empty() && scene.debug <= 2 {
                rp.set_pipeline(&pipes.water);
                self.meshes(&mut rp, &calls[5], false);
            }
            if scene.debug == 5 {
                rp.set_pipeline(&pipes.wire);
                self.meshes(&mut rp, &calls[0], true);
                self.meshes(&mut rp, &calls[5], true);
            }
            rp.set_pipeline(&pipes.sky);
            rp.draw(0..3, 0..1);
            if scene.rain > 0. && scene.debug == 0 {
                rp.set_pipeline(&pipes.weather);
                rp.set_bind_group(1, &t.light, &[]);
                rp.draw(0..6, 0..(scene.rain * 21248.) as u32);
            }
        }
        let mut screen = |pipeline: &gpu::RenderPipeline,
                          group: &gpu::BindGroup,
                          out: &gpu::TextureView,
                          ui: bool| {
            let mut rp = encoder.begin_render_pass(&gpu::RenderPassDescriptor {
                label: Some("Optics"),
                color_attachments: &[attachment(out)],
                ..Default::default()
            });
            rp.set_pipeline(pipeline);
            rp.set_bind_group(0, &self.view, &[0]);
            rp.set_bind_group(1, group, &[]);
            rp.draw(0..3, 0..1);
            if ui && !controls.is_empty() {
                g.queue
                    .write_buffer(&self.items, 0, bytemuck::cast_slice(controls));
                rp.set_pipeline(&pipes.overlay);
                rp.set_bind_group(1, &self.glyphs, &[]);
                rp.set_vertex_buffer(0, self.items.slice(..));
                rp.draw(0..6, 0..controls.len() as u32);
            }
        };
        if scene.debug == 0 {
            screen(&pipes.mist, &t.air, &t.mist, false);
            screen(&pipes.glow, &t.sample_scene, &t.a, false);
            screen(&pipes.horizontal, &t.sample_a, &t.b, false);
            screen(&pipes.vertical, &t.sample_b, &t.a, false);
        }
        screen(&pipes.finish, &t.post, view, true);
        g.queue.submit(Some(encoder.finish()));
    }
}
