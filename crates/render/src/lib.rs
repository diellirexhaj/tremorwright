//! Draws the machine on the graphics card. Each picture is the mean of many passes. Every pass has its own light, its own
//! moment within the exposure and its own shift smaller than a pixel. The mean has soft shadows, reflections, smooth edges and
//! blur of motion, and it moves by exactly as much as the machine does, even when that is a hundredth of a pixel.

mod labels;

use bytemuck::{Pod, Zeroable};
use glam::{Affine3A, Mat4, Vec3, Vec4, vec3};
use tremorwright_machine::parts::{Group, Machine, Made, Moves, Part, Pose};

pub const NODES: usize = 8;
const MOVERS: usize = 72;
const SHADOW: u32 = 4096;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Corner {
    p: [f32; 3],
    n: [i16; 4],
    flex: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Default)]
struct PartData {
    rest: [[f32; 4]; 3],
    apart: [f32; 4],
    size: [f32; 4],
    info: [u32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Moment {
    view: [[f32; 16]; NODES],
    movers: [[[[f32; 4]; 3]; NODES]; MOVERS],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Frame {
    back: [f32; 16],
    light_view: [f32; 16],
    eye: [f32; 4],
    light: [f32; 4],
    light_colour: [f32; 4],
    size: [f32; 4],
    look: [f32; 4],
    roll: [f32; 4],
    more: [f32; 4],
    glow: [f32; 4],
    glow_colour: [f32; 4],
}

#[derive(Clone, Debug, PartialEq)]
pub struct View {
    pub eye: Vec3,
    pub target: Vec3,
    /// Height of the view in degrees
    pub tall: f32,
    /// Nobody holds a camera quite level
    pub roll: f32,
    pub size: [u32; 2],
    pub passes: u32,
    /// 0 together, 1 taken apart
    pub apart: f32,
    /// Housings in front of this depth are cut away; 9 for none
    pub cut: f32,
    pub xray: f32,
    /// Runs the beat of the glow
    pub time: f32,
    pub glow: [f32; 3],
    pub bright: f32,
    pub bloom: f32,
    pub edge: f32,
    pub reflect: bool,
    pub hide: Vec<Group>,
    /// Leaves out what a closed housing hides anyway
    pub closed: bool,
    /// Only colours, without any light: to find out where a wrong movement comes from
    pub flat: bool,
}

impl Default for View {
    fn default() -> Self {
        Self {
            eye: vec3(-0.15, 0.95, 2.75),
            target: vec3(0.02, 0.48, 0.0),
            tall: 28.0,
            roll: 0.0,
            size: [1280, 720],
            passes: 48,
            apart: 0.0,
            cut: 9.0,
            xray: 0.0,
            time: 0.0,
            glow: [3.2, 0.55, 0.05],
            bright: 1.0,
            bloom: 0.35,
            edge: 0.35,
            reflect: true,
            hide: Vec::new(),
            closed: false,
            flat: false,
        }
    }
}

impl View {
    fn matrix(&self, shake: &Shake) -> Mat4 {
        let front = (self.target - self.eye).normalize();
        let right = front.cross(Vec3::Y).normalize();
        let up = right.cross(front);
        let eye = self.eye + right * shake.shift[0] + up * shake.shift[1];
        let front = (front + right * shake.lean[0] + up * shake.lean[1]).normalize();
        let up = (up + right * (shake.lean[2] + self.roll)).normalize();
        glam::camera::rh::proj::directx::perspective(self.tall.to_radians(), self.size[0] as f32 / self.size[1] as f32, 0.05, 40.0)
            * glam::camera::rh::view::look_to_mat4(eye, front, up)
    }

    /// Where a point of the room lies in the picture, in pixels
    pub fn project(&self, p: Vec3) -> [f32; 2] {
        let c = self.matrix(&Shake::default()) * p.extend(1.0);
        [(c.x / c.w * 0.5 + 0.5) * self.size[0] as f32, (0.5 - c.y / c.w * 0.5) * self.size[1] as f32]
    }
}

/// Movement of the camera: shift in m, turn in rad
#[derive(Clone, Copy, Default)]
pub struct Shake {
    pub shift: [f32; 2],
    pub lean: [f32; 3],
}

/// When one picture of a film is taken, in seconds
#[derive(Clone, Copy, Default)]
pub struct Shutter {
    pub start: f64,
    /// How long each line sees the light
    pub open: f64,
    /// From the first line to the last
    pub readout: f64,
    /// Flicker of the lamps: strength, and flashes each second
    pub lamp: [f32; 2],
}

struct Draw {
    first: u32,
    count: u32,
    base: i32,
    from: u32,
    to: u32,
    kind: u32,
    group: Group,
    /// Cannot be seen while the housing is closed
    inner: bool,
}

struct Size {
    size: [u32; 2],
    depth: wgpu::TextureView,
    sums: [wgpu::TextureView; 2],
    buffers: [wgpu::TextureView; 3],
    out: wgpu::Texture,
    out_view: wgpu::TextureView,
    read: [wgpu::BindGroup; 2],
    finish: [wgpu::BindGroup; 2],
}

pub struct Renderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    corners: wgpu::Buffer,
    indices: wgpu::Buffer,
    parts: wgpu::Buffer,
    data: Vec<PartData>,
    /// Place of each part of the machine in `data`
    order: Vec<usize>,
    draws: Vec<Draw>,
    moments: wgpu::Buffer,
    frames: wgpu::Buffer,
    develop: wgpu::Buffer,
    room: u64,
    scene_layout: wgpu::BindGroupLayout,
    light_layout: wgpu::BindGroupLayout,
    read_layout: wgpu::BindGroupLayout,
    finish_layout: wgpu::BindGroupLayout,
    labels: wgpu::TextureView,
    smooth: wgpu::Sampler,
    compare: wgpu::Sampler,
    shadow: wgpu::TextureView,
    pipes: Pipes,
    scene_group: Option<wgpu::BindGroup>,
    light_group: Option<wgpu::BindGroup>,
    sized: Option<Size>,
    /// Passes that the shown picture holds already, for a view that stands still
    held: u32,
}

struct Pipes {
    solid: wgpu::RenderPipeline,
    open: wgpu::RenderPipeline,
    count: wgpu::RenderPipeline,
    cap: wgpu::RenderPipeline,
    solid_shadow: wgpu::RenderPipeline,
    open_shadow: wgpu::RenderPipeline,
    shade: wgpu::RenderPipeline,
    finish: wgpu::RenderPipeline,
}

/// A graphics card without a window
pub fn alone() -> Result<(wgpu::Device, wgpu::Queue), String> {
    let mut d = wgpu::InstanceDescriptor::new_without_display_handle_from_env();
    d.backends = wgpu::Backends::from_env().unwrap_or(wgpu::Backends::VULKAN | wgpu::Backends::DX12 | wgpu::Backends::METAL);
    let i = wgpu::Instance::new(d);
    let a =
        pollster::block_on(i.request_adapter(&wgpu::RequestAdapterOptions { power_preference: wgpu::PowerPreference::HighPerformance, ..Default::default() }))
            .map_err(|e| format!("No graphics card was found: {e}"))?;
    pollster::block_on(a.request_device(&wishes(&a))).map_err(|e| format!("The graphics card could not be opened: {e}"))
}

pub fn wishes(a: &wgpu::Adapter) -> wgpu::DeviceDescriptor<'static> {
    wgpu::DeviceDescriptor {
        label: Some("tremorwright"),
        required_features: a.features() & (wgpu::Features::INDIRECT_FIRST_INSTANCE | wgpu::Features::FLOAT32_FILTERABLE),
        required_limits: a.limits(),
        ..Default::default()
    }
}

fn rows(a: Affine3A) -> [[f32; 4]; 3] {
    let (m, t) = (a.matrix3, a.translation);
    std::array::from_fn(|r| [m.x_axis[r], m.y_axis[r], m.z_axis[r], t[r]])
}

fn mover(m: Moves) -> u32 {
    match m {
        Moves::Ground => 0,
        Moves::Body(b) => 1 + b as u32,
        Moves::Shaft(s) => 5 + s as u32,
        Moves::Middle => 9,
        Moves::Cage(k) => 10 + k as u32,
        Moves::Ball(k, i) => 16 + (k * 8 + i) as u32,
    }
}

fn movers(p: &Pose) -> Vec<Affine3A> {
    let mut all = vec![Affine3A::IDENTITY; MOVERS];
    let mut set = |m: Moves| all[mover(m) as usize] = p.place(m);
    (0..4).for_each(|b| set(Moves::Body(b)));
    (0..4).for_each(|s| set(Moves::Shaft(s)));
    set(Moves::Middle);
    for k in 0..6 {
        set(Moves::Cage(k));
        (0..8).for_each(|i| set(Moves::Ball(k, i)));
    }
    all
}

/// Numbers that spread evenly over a square
fn even(k: u32, seed: f32) -> [f32; 2] {
    let k = k as f32 + 0.5;
    [(0.5 + k * 0.754_877_7 + seed).fract(), (0.5 + k * 0.569_840_3 + seed * 1.7).fract()]
}

fn jitter(k: u32, seed: f32) -> f32 {
    (seed + k as f32 * 0.732_050_8).fract() - 0.5
}

/// Middle, half width, half height, colour, how often it is chosen. The shader knows the same lamps for reflections.
const LAMPS: [([f32; 3], [f32; 3], [f32; 3], [f32; 3], f32); 4] = [
    ([0.0, 2.6, 1.5], [3.2, 0.0, 0.0], [0.0, 0.0, 0.16], [5.6, 5.4, 5.0], 0.34),
    ([0.0, 2.6, 0.2], [3.2, 0.0, 0.0], [0.0, 0.0, 0.10], [4.2, 4.1, 3.9], 0.13),
    ([-4.0, 1.0, 2.0], [0.6, 0.0, 1.2], [0.0, 1.5, 0.0], [2.6, 3.3, 4.4], 0.18),
    ([4.0, 0.9, 2.6], [-0.5, 0.0, 0.7], [0.0, 1.1, 0.0], [3.3, 2.3, 1.4], 0.10),
];

/// Direction and strength of the light for one pass
fn light(k: u32) -> (Vec3, Vec3) {
    let which = (0.5 + (k as f32 + 0.5) * 0.618_034).fract();
    let [a, b] = even(k, 0.0);
    let mut from = 0.0;
    for (c, u, v, colour, chance) in LAMPS {
        if which < from + chance {
            let (c, u, v) = (Vec3::from(c), Vec3::from(u), Vec3::from(v));
            let p = c + u * (2.0 * a - 1.0) * 0.8 + v * (2.0 * b - 1.0);
            let far = p.length();
            let d = p / far;
            let n = u.cross(v);
            let part = 4.0 * n.length() * d.dot(n.normalize()).abs() / (far * far);
            // Stronger than in the mirror, for deeper shadows
            return (d, Vec3::from(colour) * part * 2.6 / chance);
        }
        from += chance;
    }
    let (y, turn) = (0.08 + 0.92 * a, b * std::f32::consts::TAU);
    let r = (1.0 - y * y).sqrt();
    // The wall is behind: light from the open room
    let z = (r * turn.sin()).abs() * if k.is_multiple_of(5) { -0.6 } else { 1.0 };
    let d = vec3(r * turn.cos(), y, z).normalize();
    let sky = vec3(0.12, 0.13, 0.14).lerp(vec3(0.36, 0.39, 0.43), y);
    (d, sky * std::f32::consts::TAU / (1.0 - from))
}

fn texture(d: &wgpu::Device, size: [u32; 2], format: wgpu::TextureFormat, more: wgpu::TextureUsages) -> wgpu::Texture {
    d.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width: size[0], height: size[1], depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING | more,
        view_formats: &[],
    })
}

const DEEP: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
/// For the sum of the passes. Half numbers round off what a small movement changes.
fn total(d: &wgpu::Device) -> wgpu::TextureFormat {
    if d.features().contains(wgpu::Features::FLOAT32_FILTERABLE) { wgpu::TextureFormat::Rgba32Float } else { DEEP }
}
const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
/// With a counter for each pixel, for the cut
const DEPTH_COUNT: wgpu::TextureFormat = wgpu::TextureFormat::Depth24PlusStencil8;
const OUT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

impl Renderer {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, machine: &Machine) -> Self {
        use wgpu::util::DeviceExt as _;
        let make = |label, bytes: &[u8], usage| device.create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some(label), contents: bytes, usage });
        let (mut corners, mut indices, mut places) = (Vec::<Corner>::new(), Vec::<u32>::new(), Vec::new());
        for m in &machine.meshes {
            places.push((indices.len() as u32, m.i.len() as u32, corners.len() as i32));
            corners.extend(m.v.iter().map(|v| Corner { p: v.p.into(), n: [v.n.x, v.n.y, v.n.z, 0.0].map(|c| (c * 32767.0) as i16), flex: v.flex }));
            indices.extend(&m.i);
        }
        let kind = |p: &Part| match (p.group, p.shell || p.made == Made::Glass) {
            (Group::Room, _) if matches!(p.made, Made::Floor | Made::Wall) => 2,
            (_, true) => 1,
            _ => 0,
        };
        let inner = |p: &Part| matches!(p.moves, Moves::Ball(..) | Moves::Cage(_) | Moves::Middle) || matches!(p.made, Made::Copper | Made::Laminate);
        let mut sorted: Vec<usize> = (0..machine.parts.len()).collect();
        sorted.sort_by_key(|i| (kind(&machine.parts[*i]), inner(&machine.parts[*i]), machine.parts[*i].group, machine.parts[*i].mesh));
        let mut order = vec![0; sorted.len()];
        let mut data = Vec::new();
        let mut draws: Vec<Draw> = Vec::new();
        for (at, i) in sorted.iter().enumerate() {
            let p = &machine.parts[*i];
            order[*i] = at;
            let half = machine.meshes[p.mesh].v.iter().fold(Vec3::splat(1e-6), |m, v| m.max(v.p.abs()));
            let seed = (*i as f32 * 0.618_034).fract();
            data.push(PartData {
                rest: rows(p.place),
                apart: p.apart.extend(seed).into(),
                size: [half.x, half.y, 0.0, 0.0],
                info: [p.made as u32, mover(p.moves), p.label, u32::from(p.shell)],
            });
            let (first, count, base) = places[p.mesh];
            match draws.last_mut() {
                Some(d) if (d.first, d.base, d.kind, d.group, d.inner) == (first, base, kind(p), p.group, inner(p)) => d.to += 1,
                _ => draws.push(Draw { first, count, base, from: at as u32, to: at as u32 + 1, kind: kind(p), group: p.group, inner: inner(p) }),
            }
        }
        let corners = make("corners", bytemuck::cast_slice(&corners), wgpu::BufferUsages::VERTEX);
        let indices = make("indices", bytemuck::cast_slice(&indices), wgpu::BufferUsages::INDEX);
        let parts = make("parts", bytemuck::cast_slice(&data), wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST);
        let develop = make("develop", bytemuck::bytes_of(&[1f32, 0.35, 0.35, 0.0]), wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST);

        let pictures = labels::all();
        let labels = device
            .create_texture_with_data(
                queue,
                &wgpu::TextureDescriptor {
                    label: Some("labels"),
                    size: wgpu::Extent3d { width: labels::W as u32, height: labels::H as u32, depth_or_array_layers: pictures.len() as u32 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Rgba8UnormSrgb,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                },
                wgpu::util::TextureDataOrder::LayerMajor,
                &pictures.concat(),
            )
            .create_view(&wgpu::TextureViewDescriptor { dimension: Some(wgpu::TextureViewDimension::D2Array), ..Default::default() });
        let smooth = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let compare = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            compare: Some(wgpu::CompareFunction::LessEqual),
            ..Default::default()
        });
        let shadow = texture(device, [SHADOW; 2], DEPTH, wgpu::TextureUsages::empty()).create_view(&Default::default());

        let both = wgpu::ShaderStages::VERTEX_FRAGMENT;
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry { binding, visibility: both, ty, count: None };
        let buffer = |moving, uniform| wgpu::BindingType::Buffer {
            ty: if uniform { wgpu::BufferBindingType::Uniform } else { wgpu::BufferBindingType::Storage { read_only: true } },
            has_dynamic_offset: moving,
            min_binding_size: None,
        };
        let picture = |filterable, dim| wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable },
            view_dimension: dim,
            multisampled: false,
        };
        let deep =
            wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Depth, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false };
        let flat = wgpu::TextureViewDimension::D2;
        let sampler = |t| wgpu::BindingType::Sampler(t);
        let layout = |entries: &[wgpu::BindGroupLayoutEntry]| device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: None, entries });
        let scene_layout = layout(&[
            entry(0, buffer(true, false)),
            entry(1, buffer(true, false)),
            entry(2, buffer(false, false)),
            entry(3, picture(true, wgpu::TextureViewDimension::D2Array)),
            entry(4, sampler(wgpu::SamplerBindingType::Filtering)),
        ]);
        let light_layout = layout(&[entry(0, buffer(true, false)), entry(1, buffer(true, false))]);
        let read_layout = layout(&[
            entry(0, picture(true, flat)),
            entry(1, picture(true, flat)),
            entry(2, picture(true, flat)),
            entry(3, deep),
            entry(4, deep),
            entry(5, sampler(wgpu::SamplerBindingType::Comparison)),
            entry(6, picture(true, flat)),
            entry(7, sampler(wgpu::SamplerBindingType::Filtering)),
        ]);
        let finish_layout = layout(&[entry(0, picture(true, flat)), entry(1, sampler(wgpu::SamplerBindingType::Filtering)), entry(2, buffer(false, true))]);

        let module =
            |label, text: &str| device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some(label), source: wgpu::ShaderSource::Wgsl(text.into()) });
        let (scene, lights) = (module("scene", include_str!("scene.wgsl")), module("light", include_str!("light.wgsl")));
        let plan = |groups: &[Option<&wgpu::BindGroupLayout>]| {
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: None, bind_group_layouts: groups, immediate_size: 0 })
        };
        let (scene_plan, light_plan, finish_plan) =
            (plan(&[Some(&scene_layout)]), plan(&[Some(&light_layout), Some(&read_layout)]), plan(&[Some(&finish_layout)]));
        let corner = wgpu::VertexBufferLayout {
            array_stride: size_of::<Corner>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Snorm16x4, 2 => Float32],
        };
        let solid = |shadow: bool, open: bool, count: bool| {
            let targets = [Some(DEEP.into()), Some(DEEP.into()), Some(DEEP.into())];
            let blind = [(); 3].map(|_| Some(wgpu::ColorTargetState { format: DEEP, blend: None, write_mask: wgpu::ColorWrites::empty() }));
            // The shadow of a closed part needs no look at its surface
            let paint = !(shadow && !open);
            let step = |pass_op| wgpu::StencilFaceState { pass_op, ..Default::default() };
            let stencil = if count {
                wgpu::StencilState {
                    front: step(wgpu::StencilOperation::DecrementWrap),
                    back: step(wgpu::StencilOperation::IncrementWrap),
                    read_mask: 255,
                    write_mask: 255,
                }
            } else {
                Default::default()
            };
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("parts"),
                layout: Some(&scene_plan),
                vertex: wgpu::VertexState {
                    module: &scene,
                    entry_point: Some(if shadow { "vs_shadow" } else { "vs" }),
                    compilation_options: Default::default(),
                    buffers: &[Some(corner.clone())],
                },
                primitive: wgpu::PrimitiveState { cull_mode: if open { None } else { Some(wgpu::Face::Back) }, ..Default::default() },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: if shadow { DEPTH } else { DEPTH_COUNT },
                    depth_write_enabled: Some(!count),
                    depth_compare: Some(if count { wgpu::CompareFunction::Always } else { wgpu::CompareFunction::Less }),
                    stencil,
                    bias: if shadow { wgpu::DepthBiasState { constant: 1, slope_scale: 1.5, clamp: 0.0 } } else { Default::default() },
                }),
                multisample: Default::default(),
                fragment: paint.then_some(wgpu::FragmentState {
                    module: &scene,
                    entry_point: Some(if shadow {
                        "fs_shadow"
                    } else if count {
                        "fs_count"
                    } else {
                        "fs"
                    }),
                    compilation_options: Default::default(),
                    targets: if shadow {
                        &[]
                    } else if count {
                        &blind
                    } else {
                        &targets
                    },
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let full = |plan: &wgpu::PipelineLayout, name, format: wgpu::TextureFormat| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(name),
                layout: Some(plan),
                vertex: wgpu::VertexState { module: &lights, entry_point: Some("full"), compilation_options: Default::default(), buffers: &[] },
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &lights,
                    entry_point: Some(name),
                    compilation_options: Default::default(),
                    targets: &[Some(format.into())],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let cap = {
            let face = wgpu::StencilFaceState { compare: wgpu::CompareFunction::NotEqual, ..Default::default() };
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("cap"),
                layout: Some(&scene_plan),
                vertex: wgpu::VertexState { module: &scene, entry_point: Some("vs_cap"), compilation_options: Default::default(), buffers: &[] },
                primitive: Default::default(),
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH_COUNT,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::Less),
                    stencil: wgpu::StencilState { front: face, back: face, read_mask: 255, write_mask: 0 },
                    bias: Default::default(),
                }),
                multisample: Default::default(),
                fragment: Some(wgpu::FragmentState {
                    module: &scene,
                    entry_point: Some("fs_cap"),
                    compilation_options: Default::default(),
                    targets: &[Some(DEEP.into()), Some(DEEP.into()), Some(DEEP.into())],
                }),
                multiview_mask: None,
                cache: None,
            })
        };
        let pipes = Pipes {
            solid: solid(false, false, false),
            open: solid(false, true, false),
            count: solid(false, true, true),
            cap,
            solid_shadow: solid(true, false, false),
            open_shadow: solid(true, true, false),
            shade: full(&light_plan, "shade", total(device)),
            finish: full(&finish_plan, "finish", OUT),
        };
        let empty = |label| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: 256,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        Self {
            device: device.clone(),
            queue: queue.clone(),
            corners,
            indices,
            parts,
            data,
            order,
            draws,
            moments: empty("moments"),
            frames: empty("frames"),
            develop,
            room: 0,
            scene_layout,
            light_layout,
            read_layout,
            finish_layout,
            labels,
            smooth,
            compare,
            shadow,
            pipes,
            scene_group: None,
            light_group: None,
            sized: None,
            held: 0,
        }
    }

    /// How strongly each part glows, by its number in the machine
    pub fn glow(&mut self, of: impl Fn(usize) -> f32) {
        let mut new = false;
        for (i, at) in self.order.iter().enumerate() {
            let g = of(i);
            new |= self.data[*at].size[2] != g;
            self.data[*at].size[2] = g;
        }
        if new {
            self.held = 0;
            self.queue.write_buffer(&self.parts, 0, bytemuck::cast_slice(&self.data));
        }
    }

    fn step(size: usize) -> u64 {
        (size as u64).next_multiple_of(256)
    }

    fn space(&mut self, passes: u64) {
        if self.room >= passes {
            return;
        }
        let d = &self.device;
        let make = |label, one| {
            d.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: Self::step(one) * passes,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        self.moments = make("moments", size_of::<Moment>());
        self.frames = make("frames", size_of::<Frame>());
        self.room = passes;
        let part = |b, size: usize| wgpu::BindingResource::Buffer(wgpu::BufferBinding { buffer: b, offset: 0, size: wgpu::BufferSize::new(size as u64) });
        let e = |binding, resource| wgpu::BindGroupEntry { binding, resource };
        self.scene_group = Some(d.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.scene_layout,
            entries: &[
                e(0, part(&self.frames, size_of::<Frame>())),
                e(1, part(&self.moments, size_of::<Moment>())),
                e(2, self.parts.as_entire_binding()),
                e(3, wgpu::BindingResource::TextureView(&self.labels)),
                e(4, wgpu::BindingResource::Sampler(&self.smooth)),
            ],
        }));
        self.light_group = Some(d.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.light_layout,
            entries: &[e(0, part(&self.frames, size_of::<Frame>())), e(1, part(&self.moments, size_of::<Moment>()))],
        }));
    }

    fn fit(&mut self, size: [u32; 2]) {
        if self.sized.as_ref().is_some_and(|s| s.size == size) {
            return;
        }
        self.held = 0;
        let d = &self.device;
        let view = |f| texture(d, size, f, wgpu::TextureUsages::empty()).create_view(&Default::default());
        let deep = texture(d, size, DEPTH_COUNT, wgpu::TextureUsages::empty());
        let depth = deep.create_view(&Default::default());
        let depth_only = deep.create_view(&wgpu::TextureViewDescriptor { aspect: wgpu::TextureAspect::DepthOnly, ..Default::default() });
        let (sums, buffers) = ([view(total(&self.device)), view(total(&self.device))], [view(DEEP), view(DEEP), view(DEEP)]);
        let out = texture(d, size, OUT, wgpu::TextureUsages::COPY_SRC);
        let out_view = out.create_view(&Default::default());
        let e = |binding, resource| wgpu::BindGroupEntry { binding, resource };
        let t = wgpu::BindingResource::TextureView;
        let read = std::array::from_fn(|i| {
            d.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &self.read_layout,
                entries: &[
                    e(0, t(&buffers[0])),
                    e(1, t(&buffers[1])),
                    e(2, t(&buffers[2])),
                    e(3, t(&depth_only)),
                    e(4, t(&self.shadow)),
                    e(5, wgpu::BindingResource::Sampler(&self.compare)),
                    e(6, t(&sums[i])),
                    e(7, wgpu::BindingResource::Sampler(&self.smooth)),
                ],
            })
        });
        let finish = std::array::from_fn(|i| {
            d.create_bind_group(&wgpu::BindGroupDescriptor {
                label: None,
                layout: &self.finish_layout,
                entries: &[e(0, t(&sums[i])), e(1, wgpu::BindingResource::Sampler(&self.smooth)), e(2, self.develop.as_entire_binding())],
            })
        });
        self.sized = Some(Size { size, depth, sums, buffers, out, out_view, read, finish });
    }

    /// Draws one picture. `moment` tells how machine and camera stand at a time.
    pub fn draw(&mut self, v: &View, shutter: Shutter, moment: &dyn Fn(f64) -> (Pose, Shake)) {
        self.held = 0;
        self.more(v, shutter, moment);
    }

    /// Adds passes to the picture that is there, for a view that stands still. Gives back how many it holds.
    pub fn more(&mut self, v: &View, shutter: Shutter, moment: &dyn Fn(f64) -> (Pose, Shake)) -> u32 {
        let passes = v.passes.max(1);
        self.fit(v.size);
        self.space(passes as u64);
        let nodes = if shutter.readout > 0.0 { NODES } else { 1 };
        let (moment_step, frame_step) = (Self::step(size_of::<Moment>()), Self::step(size_of::<Frame>()));
        let mut moments = vec![0u8; (moment_step * passes as u64) as usize];
        let mut frames = vec![0u8; (frame_step * passes as u64) as usize];
        let held = self.held;
        for j in 0..passes {
            let k = held + j;
            let along = (k as f64 * 0.618_034 + 0.31).fract();
            let start = shutter.start + shutter.open * along;
            let mut m: Moment = Zeroable::zeroed();
            for n in 0..nodes {
                let (pose, shake) = moment(start + shutter.readout * n as f64 / (NODES - 1) as f64);
                m.view[n] = v.matrix(&shake).to_cols_array();
                for (to, a) in m.movers.iter_mut().zip(movers(&pose)) {
                    to[n] = rows(a);
                }
            }
            let (dir, colour) = light(k);
            let reach = 1.55 + 0.75 * v.apart;
            let centre = vec3(0.12, 0.55, 0.05 + 0.25 * v.apart);
            let up = if dir.y > 0.95 { Vec3::X } else { Vec3::Y };
            // Never the same grid twice, so that the edges of shadows are soft and move evenly
            let centre = centre + vec3(jitter(k, 0.11), jitter(k, 0.53), jitter(k, 0.77)) * (2.0 * reach / SHADOW as f32);
            let light_view = glam::camera::rh::proj::directx::orthographic(-reach, reach, -reach, reach, 0.0, 8.0)
                * glam::camera::rh::view::look_at_mat4(centre + dir * 4.0, centre, up);
            let [jx, jy] = even(k, 0.37);
            let lamp = shutter.lamp;
            let f = Frame {
                back: Mat4::from_cols_array(&m.view[0]).inverse().to_cols_array(),
                light_view: light_view.to_cols_array(),
                eye: v.eye.extend((jx * 2.0 - 1.0) / v.size[0] as f32).into(),
                light: dir.extend(0.0).into(),
                light_colour: (colour * v.bright).extend(0.0).into(),
                size: [v.size[0] as f32, v.size[1] as f32, k as f32, 0.0],
                look: [v.apart, v.cut, v.xray, v.time],
                roll: [
                    nodes as f32,
                    0.0,
                    lamp[0],
                    (std::f64::consts::TAU * lamp[1] as f64 * (shutter.start + 0.5 * shutter.open)).rem_euclid(std::f64::consts::TAU) as f32,
                ],
                more: [std::f32::consts::TAU * lamp[1] * shutter.readout as f32, k as f32, v.bright, f32::from(v.reflect)],
                glow: [f32::from(v.flat), 0.0, 0.0, 0.0],
                glow_colour: Vec4::new(v.glow[0], v.glow[1], v.glow[2], (jy * 2.0 - 1.0) / v.size[1] as f32).into(),
            };
            let (a, b) = ((j as u64 * moment_step) as usize, (j as u64 * frame_step) as usize);
            moments[a..a + size_of::<Moment>()].copy_from_slice(bytemuck::bytes_of(&m));
            frames[b..b + size_of::<Frame>()].copy_from_slice(bytemuck::bytes_of(&f));
        }
        self.queue.write_buffer(&self.moments, 0, &moments);
        self.queue.write_buffer(&self.frames, 0, &frames);
        self.queue.write_buffer(&self.develop, 0, bytemuck::bytes_of(&[1f32, v.bloom, v.edge, 0.0]));

        let s = self.sized.as_ref().unwrap();
        let open_up = v.cut < 1.0 || v.xray > 0.0;
        let mut last = 0;
        // Short pieces, so that other programs get the card in between
        for piece in (0..passes).collect::<Vec<_>>().chunks(8) {
            let mut e = self.device.create_command_encoder(&Default::default());
            for j in piece {
                let at = [(*j as u64 * frame_step) as u32, (*j as u64 * moment_step) as u32];
                let depth = |view| {
                    Some(wgpu::RenderPassDepthStencilAttachment {
                        view,
                        depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                        stencil_ops: None,
                    })
                };
                let counted = wgpu::Operations { load: wgpu::LoadOp::Clear(0), store: wgpu::StoreOp::Discard };
                {
                    let mut p = e.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("shadow"),
                        color_attachments: &[],
                        depth_stencil_attachment: depth(&self.shadow),
                        timestamp_writes: None,
                        occlusion_query_set: None,
                        multiview_mask: None,
                    });
                    self.parts_into(&mut p, v, &at, [&self.pipes.solid_shadow, &self.pipes.open_shadow], true, open_up);
                }
                {
                    let one = |view| {
                        Some(wgpu::RenderPassColorAttachment {
                            view,
                            depth_slice: None,
                            resolve_target: None,
                            ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
                        })
                    };
                    let mut p = e.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("parts"),
                        color_attachments: &[one(&s.buffers[0]), one(&s.buffers[1]), one(&s.buffers[2])],
                        depth_stencil_attachment: depth(&s.depth).map(|d| wgpu::RenderPassDepthStencilAttachment { stencil_ops: Some(counted), ..d }),
                        timestamp_writes: None,
                        occlusion_query_set: None,
                        multiview_mask: None,
                    });
                    self.parts_into(&mut p, v, &at, [&self.pipes.solid, &self.pipes.open], false, open_up);
                    if v.cut < 1.0 && v.xray == 0.0 {
                        p.set_pipeline(&self.pipes.count);
                        for d in self.draws.iter().filter(|d| d.kind == 1 && !v.hide.contains(&d.group)) {
                            p.draw_indexed(d.first..d.first + d.count, d.base, d.from..d.to);
                        }
                        p.set_pipeline(&self.pipes.cap);
                        p.draw(0..3, 0..1);
                    }
                }
                let k = ((held + j) % 2) as usize;
                let mut p = self.screen(&mut e, &s.sums[1 - k]);
                p.set_pipeline(&self.pipes.shade);
                p.set_bind_group(0, self.light_group.as_ref().unwrap(), &at);
                p.set_bind_group(1, &s.read[k], &[]);
                p.draw(0..3, 0..1);
                last = 1 - k;
            }
            self.queue.submit([e.finish()]);
        }
        let mut e = self.device.create_command_encoder(&Default::default());
        {
            let mut p = self.screen(&mut e, &s.out_view);
            p.set_pipeline(&self.pipes.finish);
            p.set_bind_group(0, &s.finish[last], &[]);
            p.draw(0..3, 0..1);
        }
        self.queue.submit([e.finish()]);
        self.held += passes;
        self.held
    }

    /// Forgets the picture, because something in it changed.
    pub fn restart(&mut self) {
        self.held = 0;
    }

    fn screen<'a>(&self, e: &'a mut wgpu::CommandEncoder, to: &wgpu::TextureView) -> wgpu::RenderPass<'a> {
        e.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("screen"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: to,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        })
    }

    fn parts_into(&self, p: &mut wgpu::RenderPass<'_>, v: &View, at: &[u32; 2], pipes: [&wgpu::RenderPipeline; 2], shadow: bool, open_up: bool) {
        p.set_bind_group(0, self.scene_group.as_ref().unwrap(), at);
        p.set_vertex_buffer(0, self.corners.slice(..));
        p.set_index_buffer(self.indices.slice(..), wgpu::IndexFormat::Uint32);
        let mut now = None;
        for d in &self.draws {
            if v.hide.contains(&d.group) || (v.closed && d.inner) || (shadow && d.kind == 2) {
                continue;
            }
            // A closed housing is drawn like any other part
            let which = usize::from(d.kind == 1 && open_up);
            if now != Some(which) {
                p.set_pipeline(pipes[which]);
                now = Some(which);
            }
            p.draw_indexed(d.first..d.first + d.count, d.base, d.from..d.to);
        }
    }

    pub fn view(&self) -> Option<&wgpu::TextureView> {
        self.sized.as_ref().map(|s| &s.out_view)
    }

    /// The picture as red, green, blue and alpha bytes
    pub fn read(&self) -> Result<Vec<u8>, String> {
        let s = self.sized.as_ref().ok_or("nothing was drawn yet")?;
        let [w, h] = s.size;
        let row = (w * 4).next_multiple_of(256);
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: (row * h) as u64,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut e = self.device.create_command_encoder(&Default::default());
        e.copy_texture_to_buffer(
            s.out.as_image_copy(),
            wgpu::TexelCopyBufferInfo { buffer: &buffer, layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: None } },
            wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        );
        let index = self.queue.submit([e.finish()]);
        buffer.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        self.device.poll(wgpu::PollType::Wait { submission_index: Some(index), timeout: None }).map_err(|e| e.to_string())?;
        let map = buffer.slice(..).get_mapped_range().map_err(|e| e.to_string())?;
        let mut out = Vec::with_capacity((w * h * 4) as usize);
        (0..h as usize).for_each(|y| out.extend_from_slice(&map[y * row as usize..][..w as usize * 4]));
        Ok(out)
    }
}
