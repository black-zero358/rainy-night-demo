use crate::{Player, Scene, player::Item, scene::Frame, vehicle::Car};
use wgpu::{
    self as gpu,
    util::{BufferInitDescriptor, DeviceExt, TextureDataOrder},
};

pub type Result<T> = std::result::Result<T, String>;
pub const FORMAT: gpu::TextureFormat = gpu::TextureFormat::Rgba8Unorm;
const DEPTH: gpu::TextureFormat = gpu::TextureFormat::Depth24Plus;

// Larger drops falling in groups from the canopy. Each entry is an impact
// point on the surveyed pavement, contact time and relative splash energy.
const DRIPS: &[[f32; 4]] = &[
    [749., 721., 0.24, 0.54],
    [1345., 863., 0.78, 0.45],
    [1038., 635., 1.17, 0.49],
    [733., 561., 1.52, 0.61],
    [1421., 816., 1.80, 0.72],
    [1111., 769., 2.13, 0.58],
    [1428., 670., 2.377, 1.00],
    [1514., 969., 2.70, 0.43],
    [725., 804., 3.17, 0.56],
    [1203., 729., 3.469, 0.76],
    [1518., 835., 3.84, 0.42],
    [1406., 694., 4.111, 0.77],
    [1594., 833., 4.31, 0.51],
    [1038., 989., 4.753, 0.54],
    [1465., 999., 4.954, 0.60],
    [1417., 966., 5.193, 0.63],
    [1571., 823., 5.48, 0.36],
    [1128., 735., 5.78, 0.63],
    [1530., 760., 6.32, 0.43],
    [1481., 949., 6.802, 0.61],
    [1055., 894., 7.13, 0.49],
    [1336., 924., 7.53, 0.38],
    [795., 909., 8.15, 0.57],
    [1483., 711., 10.27, 0.71],
    [1102., 669., 13.57, 0.56],
    [1554., 771., 14.45, 0.65],
    [910., 856., 16.45, 0.41],
    [1439., 808., 18.45, 0.50],
    [768., 832., 19.46, 0.79],
];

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
        gpu::TextureUsages::RENDER_ATTACHMENT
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

fn textures(
    device: &gpu::Device,
    views: &[&gpu::TextureView],
) -> (gpu::BindGroupLayout, gpu::BindGroup) {
    let sampler = device.create_sampler(&gpu::SamplerDescriptor {
        label: Some("Bilinear clamp"),
        mag_filter: gpu::FilterMode::Linear,
        min_filter: gpu::FilterMode::Linear,
        ..Default::default()
    });
    let mut layout = vec![gpu::BindGroupLayoutEntry {
        binding: 0,
        visibility: gpu::ShaderStages::VERTEX_FRAGMENT,
        ty: gpu::BindingType::Sampler(gpu::SamplerBindingType::Filtering),
        count: None,
    }];
    let mut entries = vec![gpu::BindGroupEntry {
        binding: 0,
        resource: gpu::BindingResource::Sampler(&sampler),
    }];
    for (i, view) in views.iter().enumerate() {
        let binding = i as u32 + 1;
        layout.push(gpu::BindGroupLayoutEntry {
            binding,
            visibility: gpu::ShaderStages::VERTEX_FRAGMENT,
            ty: gpu::BindingType::Texture {
                sample_type: gpu::TextureSampleType::Float { filterable: true },
                view_dimension: gpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        });
        entries.push(gpu::BindGroupEntry {
            binding,
            resource: gpu::BindingResource::TextureView(view),
        });
    }
    let layout = device.create_bind_group_layout(&gpu::BindGroupLayoutDescriptor {
        label: Some("Scene textures"),
        entries: &layout,
    });
    let group = device.create_bind_group(&gpu::BindGroupDescriptor {
        label: Some("Scene textures"),
        layout: &layout,
        entries: &entries,
    });
    (layout, group)
}

struct Pipeline<'a> {
    shader: &'a str,
    vertex: &'a str,
    fragment: &'a str,
    format: gpu::TextureFormat,
    layouts: &'a [&'a gpu::BindGroupLayout],
    buffers: &'a [gpu::VertexBufferLayout<'a>],
    depth: bool,
    blend: Option<gpu::BlendState>,
}
impl Pipeline<'_> {
    fn make(self, device: &gpu::Device) -> gpu::RenderPipeline {
        let source = format!(
            "{}\n{}",
            include_str!("../shaders/common.wgsl"),
            self.shader
        );
        let shader = device.create_shader_module(gpu::ShaderModuleDescriptor {
            label: Some(self.fragment),
            source: gpu::ShaderSource::Wgsl(source.into()),
        });
        let layout = device.create_pipeline_layout(&gpu::PipelineLayoutDescriptor {
            label: Some(self.fragment),
            bind_group_layouts: self.layouts,
            push_constant_ranges: &[],
        });
        device.create_render_pipeline(&gpu::RenderPipelineDescriptor {
            label: Some(self.fragment),
            layout: Some(&layout),
            vertex: gpu::VertexState {
                module: &shader,
                entry_point: Some(self.vertex),
                compilation_options: Default::default(),
                buffers: self.buffers,
            },
            primitive: Default::default(),
            depth_stencil: self.depth.then_some(gpu::DepthStencilState {
                format: DEPTH,
                depth_write_enabled: true,
                depth_compare: gpu::CompareFunction::LessEqual,
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            fragment: Some(gpu::FragmentState {
                module: &shader,
                entry_point: Some(self.fragment),
                compilation_options: Default::default(),
                targets: &[Some(gpu::ColorTargetState {
                    format: self.format,
                    blend: self.blend,
                    write_mask: gpu::ColorWrites::ALL,
                })],
            }),
            multiview: None,
            cache: None,
        })
    }
}

#[derive(Default, Clone, Copy, PartialEq, Debug)]
pub enum Quality {
    Economy,
    Balanced,
    #[default]
    High,
    Ultra,
}
impl Quality {
    fn config(self) -> (u32, u32, u32) {
        match self {
            Self::Economy => (256, 144, 5),
            Self::Balanced => (320, 180, 6),
            Self::High => (640, 360, 12),
            Self::Ultra => (960, 540, 20),
        }
    }
}

struct LightingPass {
    pipeline: gpu::RenderPipeline,
    image: gpu::TextureView,
    binding: gpu::BindGroup,
}

pub struct Renderer {
    uniform: gpu::Buffer,
    camera: gpu::BindGroup,
    scene: gpu::BindGroup,
    car: gpu::RenderPipeline,
    cars: gpu::TextureView,
    depth: gpu::TextureView,
    vehicle: (gpu::Buffer, u32),
    volume: gpu::RenderPipeline,
    lights: gpu::TextureView,
    lighting: Option<LightingPass>,
    street: gpu::RenderPipeline,
    rain: gpu::RenderPipeline,
    splashes: gpu::RenderPipeline,
    drips: gpu::Buffer,
    interface: gpu::RenderPipeline,
    glyphs: gpu::BindGroup,
    items: gpu::Buffer,
    srgb: bool,
    steps: u32,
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

impl Renderer {
    pub fn new(g: &Gpu, format: gpu::TextureFormat, quality: Quality) -> Result<Self> {
        let device = &g.device;
        let uniform = device.create_buffer_init(&BufferInitDescriptor {
            label: Some("Frame clock and optics"),
            contents: &[0; size_of::<Frame>()],
            usage: gpu::BufferUsages::UNIFORM | gpu::BufferUsages::COPY_DST,
        });
        let camera_layout = device.create_bind_group_layout(&gpu::BindGroupLayoutDescriptor {
            label: Some("Frame"),
            entries: &[gpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: gpu::ShaderStages::VERTEX_FRAGMENT,
                ty: gpu::BindingType::Buffer {
                    ty: gpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let camera = device.create_bind_group(&gpu::BindGroupDescriptor {
            label: Some("Frame"),
            layout: &camera_layout,
            entries: &[gpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            }],
        });
        let (lw, lh, steps) = quality.config();
        let lights =
            offscreen(device, lw, lh, FORMAT, "Light field").create_view(&Default::default());
        let cars = offscreen(device, 960, 540, FORMAT, "Vehicles").create_view(&Default::default());
        let depth =
            offscreen(device, 960, 540, DEPTH, "Vehicle depth").create_view(&Default::default());
        let (tex_layout, scene) = textures(
            device,
            &[
                &asset(g, include_bytes!("../assets/night.jpg"), "Indirect light")?,
                &asset(
                    g,
                    include_bytes!("../assets/surface.jpg"),
                    "Street reflectance",
                )?,
                &asset(
                    g,
                    include_bytes!("../assets/response.png"),
                    "Specular lobes",
                )?,
                &asset(
                    g,
                    include_bytes!("../assets/geometry.png"),
                    "Depth and surface IDs",
                )?,
                &asset(
                    g,
                    include_bytes!("../assets/tail.png"),
                    "Brake light response",
                )?,
                &lights,
                &cars,
            ],
        );
        let volume = Pipeline {
            shader: include_str!("../shaders/air.wgsl"),
            vertex: "fullscreen",
            fragment: "light_field",
            format: FORMAT,
            layouts: &[&camera_layout],
            buffers: &[],
            depth: false,
            blend: None,
        }
        .make(device);
        let car = Pipeline {
            shader: include_str!("../shaders/car.wgsl"),
            vertex: "car_vertex",
            fragment: "car_fragment",
            format: FORMAT,
            layouts: &[&camera_layout],
            buffers: &[gpu::VertexBufferLayout {
                array_stride: 16,
                step_mode: gpu::VertexStepMode::Vertex,
                attributes: &gpu::vertex_attr_array![0=>Float32x4],
            }],
            depth: true,
            blend: None,
        }
        .make(device);
        let make_street =
            |fragment: &str, target: gpu::TextureFormat, extra: Option<&gpu::BindGroupLayout>| {
                let mut layouts = vec![&camera_layout, &tex_layout];
                layouts.extend(extra);
                Pipeline {
                    shader: include_str!("../shaders/street.wgsl"),
                    vertex: "fullscreen",
                    fragment,
                    format: target,
                    layouts: &layouts,
                    buffers: &[],
                    depth: false,
                    blend: None,
                }
                .make(device)
            };
        let (street, lighting) = if matches!(quality, Quality::Economy | Quality::Balanced) {
            let image = offscreen(device, 2 * lw, 2 * lh, FORMAT, "Scattered light")
                .create_view(&Default::default());
            let (layout, binding) = textures(device, &[&image]);
            let pipeline = make_street("illuminate", FORMAT, None);
            let resolve = make_street("resolve_street", format, Some(&layout));
            (
                resolve,
                Some(LightingPass {
                    pipeline,
                    image,
                    binding,
                }),
            )
        } else {
            (make_street("street", format, None), None)
        };
        let drop_pipeline = |vertex: &str, buffers: &[gpu::VertexBufferLayout<'_>]| {
            Pipeline {
                shader: include_str!("../shaders/rain.wgsl"),
                vertex,
                fragment: "rain_fragment",
                format,
                layouts: &[&camera_layout, &tex_layout],
                buffers,
                depth: false,
                blend: Some(gpu::BlendState {
                    color: gpu::BlendComponent {
                        src_factor: gpu::BlendFactor::One,
                        dst_factor: gpu::BlendFactor::One,
                        operation: gpu::BlendOperation::Add,
                    },
                    alpha: gpu::BlendComponent::OVER,
                }),
            }
            .make(device)
        };
        let rain = drop_pipeline("rain_vertex", &[]);
        let splashes = drop_pipeline(
            "splash_vertex",
            &[gpu::VertexBufferLayout {
                array_stride: 16,
                step_mode: gpu::VertexStepMode::Instance,
                attributes: &gpu::vertex_attr_array![0=>Float32x4],
            }],
        );
        let drips = device.create_buffer_init(&gpu::util::BufferInitDescriptor {
            label: Some("Canopy drip positions"),
            contents: bytemuck::cast_slice(DRIPS),
            usage: gpu::BufferUsages::VERTEX,
        });
        let (ui_layout, glyphs) = textures(
            device,
            &[&asset(
                g,
                include_bytes!("../assets/interface.png"),
                "Transport icons",
            )?],
        );
        let interface = Pipeline {
            shader: include_str!("../shaders/interface.wgsl"),
            vertex: "ui_vertex",
            fragment: "ui_fragment",
            format,
            layouts: &[&camera_layout, &ui_layout],
            buffers: &[gpu::VertexBufferLayout {
                array_stride: size_of::<Item>() as u64,
                step_mode: gpu::VertexStepMode::Instance,
                attributes: &gpu::vertex_attr_array![0=>Float32x4,1=>Float32x4,2=>Float32x4],
            }],
            depth: false,
            blend: Some(gpu::BlendState::ALPHA_BLENDING),
        }
        .make(device);
        let items = device.create_buffer(&gpu::BufferDescriptor {
            label: Some("Transport overlay"),
            size: (size_of::<Item>() * 192) as u64,
            usage: gpu::BufferUsages::COPY_DST | gpu::BufferUsages::VERTEX,
            mapped_at_creation: false,
        });
        Ok(Self {
            uniform,
            camera,
            scene,
            car,
            cars,
            depth,
            vehicle: Car::upload(device),
            volume,
            interface,
            glyphs,
            items,
            lights,
            lighting,
            street,
            rain,
            splashes,
            drips,
            srgb: format.is_srgb(),
            steps,
        })
    }

    pub fn draw(&self, g: &Gpu, view: &gpu::TextureView, width: u32, height: u32, scene: &Scene) {
        self.compose(g, view, width, height, scene, &[]);
    }

    pub fn present(
        &self,
        g: &Gpu,
        view: &gpu::TextureView,
        width: u32,
        height: u32,
        player: &Player,
    ) {
        self.compose(g, view, width, height, &player.scene, &player.controls());
    }

    fn compose(
        &self,
        g: &Gpu,
        view: &gpu::TextureView,
        width: u32,
        height: u32,
        scene: &Scene,
        controls: &[Item],
    ) {
        let frame = scene.frame(width, height, self.srgb, self.steps);
        g.queue
            .write_buffer(&self.uniform, 0, bytemuck::bytes_of(&frame));
        let mut encoder = g
            .device
            .create_command_encoder(&gpu::CommandEncoderDescriptor {
                label: Some("Rainy Night"),
            });
        {
            let mut rp = encoder.begin_render_pass(&gpu::RenderPassDescriptor {
                label: Some("Projector visibility and participating media"),
                color_attachments: &[attachment(&self.lights)],
                ..Default::default()
            });
            if frame.power[0] + frame.power[1] > 0.0001 && scene.lights > 0. {
                rp.set_pipeline(&self.volume);
                rp.set_bind_group(0, &self.camera, &[]);
                rp.draw(0..3, 0..1);
            }
        }
        {
            let mut rp = encoder.begin_render_pass(&gpu::RenderPassDescriptor {
                label: Some("Traffic"),
                color_attachments: &[attachment(&self.cars)],
                depth_stencil_attachment: Some(gpu::RenderPassDepthStencilAttachment {
                    view: &self.depth,
                    depth_ops: Some(gpu::Operations {
                        load: gpu::LoadOp::Clear(1.),
                        store: gpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            if frame.timing[3] > 0. {
                rp.set_pipeline(&self.car);
                rp.set_bind_group(0, &self.camera, &[]);
                rp.set_vertex_buffer(0, self.vehicle.0.slice(..));
                rp.draw(0..self.vehicle.1, 0..2);
            }
        }
        if let Some(pass) = &self.lighting {
            let mut rp = encoder.begin_render_pass(&gpu::RenderPassDescriptor {
                label: Some("Scattered light in film space"),
                color_attachments: &[attachment(&pass.image)],
                ..Default::default()
            });
            rp.set_pipeline(&pass.pipeline);
            rp.set_bind_group(0, &self.camera, &[]);
            rp.set_bind_group(1, &self.scene, &[]);
            rp.draw(0..3, 0..1);
        }
        {
            let mut rp = encoder.begin_render_pass(&gpu::RenderPassDescriptor {
                label: Some("Street and lens"),
                color_attachments: &[attachment(view)],
                ..Default::default()
            });
            rp.set_pipeline(&self.street);
            rp.set_bind_group(0, &self.camera, &[]);
            rp.set_bind_group(1, &self.scene, &[]);
            if let Some(pass) = &self.lighting {
                rp.set_bind_group(2, &pass.binding, &[]);
            }
            rp.draw(0..3, 0..1);
            if scene.rain > 0.0 {
                rp.set_pipeline(&self.rain);
                rp.draw(0..6, 0..((scene.rain * 3450.) as u32) * 5);
                rp.set_pipeline(&self.splashes);
                rp.set_vertex_buffer(0, self.drips.slice(..));
                rp.draw(0..6 * 44, 0..DRIPS.len() as u32);
            }
            if !controls.is_empty() {
                g.queue
                    .write_buffer(&self.items, 0, bytemuck::cast_slice(controls));
                rp.set_pipeline(&self.interface);
                rp.set_bind_group(1, &self.glyphs, &[]);
                rp.set_vertex_buffer(0, self.items.slice(..));
                rp.draw(0..6, 0..controls.len() as u32);
            }
        }
        g.queue.submit(Some(encoder.finish()));
    }
}
