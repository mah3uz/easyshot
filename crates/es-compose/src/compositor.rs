use crate::background::Background;
use crate::error::ComposeError;
use crate::gpu::{Gpu, view};
use crate::picture::{Nv12, Picture};
use crate::readback::{FrameFormat, Layout, OutputFrame, RING, Ring};
use crate::scene::{LAYER_BYTES, Step, draw_order, layer_uniforms};
use crate::self_test;
use crate::sprites::{Clip, Placed, SPRITE_BYTES, Sprites};
use es_model::studio::FramePlan;

const CANVAS: wgpu::TextureFormat = wgpu::TextureFormat::Bgra8Unorm;

pub struct Compositor {
    gpu: Gpu,
    pipelines: Pipelines,
    background: Background,
    sprites: Sprites,
    slots: Vec<LayerSlot>,
    canvas: Option<Canvas>,
    ring: Ring,
}

struct Pipelines {
    background: wgpu::RenderPipeline,
    layer: wgpu::RenderPipeline,
    sprite: wgpu::RenderPipeline,
    multiply: wgpu::RenderPipeline,
    luma: wgpu::RenderPipeline,
    chroma: wgpu::RenderPipeline,
    sampler: wgpu::Sampler,
}

enum Draw {
    Background(wgpu::BindGroup),
    Video(usize),
    Sprite {
        bind: wgpu::BindGroup,
        multiply: bool,
    },
}

struct LayerSlot {
    size: (u32, u32),
    luma: wgpu::Texture,
    chroma: wgpu::Texture,
    uniforms: wgpu::Buffer,
    bind: wgpu::BindGroup,
}

struct Canvas {
    size: (u32, u32),
    page: wgpu::Texture,
    luma: wgpu::Texture,
    chroma: wgpu::Texture,
    luma_bind: wgpu::BindGroup,
    chroma_bind: wgpu::BindGroup,
}

impl Compositor {
    pub fn new() -> Result<Self, ComposeError> {
        let vulkan = match Self::open(wgpu::Backends::VULKAN) {
            Ok(compositor) => return Ok(compositor),
            Err(e) => Box::new(e),
        };
        tracing::warn!(%vulkan, "no Vulkan compositor, trying OpenGL");
        Self::open_checked(wgpu::Backends::GL).map_err(|e| ComposeError::NoGpu {
            vulkan,
            opengl: Box::new(e),
        })
    }

    pub(crate) fn open_checked(backend: wgpu::Backends) -> Result<Self, ComposeError> {
        let mut compositor = Self::open(backend)?;
        self_test::run(&mut compositor)?;
        Ok(compositor)
    }

    fn open(backend: wgpu::Backends) -> Result<Self, ComposeError> {
        let gpu = Gpu::open(backend)?;
        let pipelines = Pipelines::new(&gpu);
        gpu.check()?;
        Ok(Self {
            gpu,
            pipelines,
            background: Background::default(),
            sprites: Sprites::default(),
            slots: Vec::new(),
            canvas: None,
            ring: Ring::default(),
        })
    }

    pub fn in_flight(&self) -> usize {
        self.ring.in_flight()
    }

    pub fn submit(
        &mut self,
        plan: &FramePlan,
        pictures: &[Picture<'_>],
        format: FrameFormat,
    ) -> Result<(), ComposeError> {
        let submitted = self.try_submit(plan, pictures, format);
        if matches!(submitted, Err(ComposeError::Gpu(_))) {
            // A texture the GPU refused must not be drawn with again.
            self.background.forget();
            self.sprites.forget();
            self.slots.clear();
            self.canvas = None;
        }
        submitted
    }

    fn try_submit(
        &mut self,
        plan: &FramePlan,
        pictures: &[Picture<'_>],
        format: FrameFormat,
    ) -> Result<(), ComposeError> {
        if self.ring.in_flight() == RING {
            return Err(ComposeError::RingFull(RING));
        }
        let steps = draw_order(plan)?;
        let size = (plan.width, plan.height);
        let layout = self.layout(format, size)?;

        let clip = Clip::to_zoomed(plan.screen.last());
        let mut draws = Vec::new();
        let mut used = 0;
        for step in steps {
            match step {
                Step::Background(style) => {
                    if let Some(texture) = self.background.texture(&self.gpu, style, size) {
                        draws.push(Draw::Background(self.gpu.bind(
                            &self.pipelines.background,
                            &[wgpu::BindGroupEntry {
                                binding: 0,
                                resource: wgpu::BindingResource::TextureView(&view(texture)),
                            }],
                        )));
                    }
                }
                Step::Annotation(layer) => {
                    let placed = self.sprites.annotation(&self.gpu, layer, clip)?;
                    draws.extend(placed.map(|p| self.sprite(&p, size)));
                }
                Step::Caption(layer) => {
                    let placed = self.sprites.caption(&self.gpu, layer, plan.width)?;
                    draws.extend(placed.map(|p| self.sprite(&p, size)));
                }
                Step::Title(layer) => {
                    let text = self.sprites.title(&self.gpu, layer)?;
                    let cover = self
                        .background
                        .texture(&self.gpu, &plan.background, size)
                        .map(|page| Placed::cover(page, layer.opacity));
                    draws.extend(cover.into_iter().chain(text).map(|p| self.sprite(&p, size)));
                }
                Step::Watermark(layer) => {
                    let placed = self.sprites.watermark(&self.gpu, layer)?;
                    draws.extend(placed.map(|p| self.sprite(&p, size)));
                }
                Step::Video(layer) => {
                    let picture = pictures
                        .iter()
                        .find(|p| p.source == layer.source && p.at == layer.at)
                        .ok_or(ComposeError::MissingPicture {
                            source_id: layer.source,
                            at: layer.at,
                        })?;
                    picture
                        .image
                        .check(self.gpu.limits.max_texture_dimension_2d)?;
                    if let Some(uniforms) = layer_uniforms(layer, &picture.image, size)? {
                        load_slot(
                            &self.gpu,
                            &self.pipelines,
                            &mut self.slots,
                            used,
                            &picture.image,
                            &uniforms,
                        );
                        draws.push(Draw::Video(used));
                        used += 1;
                    }
                }
            }
        }

        if self.canvas.as_ref().is_none_or(|c| c.size != size) {
            self.canvas = Some(Canvas::new(&self.gpu, &self.pipelines, size));
        }
        let Some(canvas) = &self.canvas else {
            return Ok(());
        };
        let mut encoder = self.gpu.device.create_command_encoder(&Default::default());
        {
            let mut pass = begin(&mut encoder, &canvas.page);
            let pipelines = &self.pipelines;
            for draw in &draws {
                let (pipeline, bind, corners) = match draw {
                    Draw::Background(bind) => (&pipelines.background, bind, 3),
                    Draw::Video(slot) => (&pipelines.layer, &self.slots[*slot].bind, 4),
                    Draw::Sprite { bind, multiply } if *multiply => (&pipelines.multiply, bind, 4),
                    Draw::Sprite { bind, .. } => (&pipelines.sprite, bind, 4),
                };
                pass.set_pipeline(pipeline);
                pass.set_bind_group(0, bind, &[]);
                pass.draw(0..corners, 0..1);
            }
        }
        let sources: &[&wgpu::Texture] = match format {
            FrameFormat::Bgra => &[&canvas.page],
            FrameFormat::Nv12 => {
                canvas.split(&mut encoder, &self.pipelines);
                &[&canvas.luma, &canvas.chroma]
            }
        };
        self.ring
            .submit(&self.gpu, encoder, sources, layout, format)
    }

    fn sprite(&self, placed: &Placed, canvas: (u32, u32)) -> Draw {
        let uniforms = self.gpu.uniforms(SPRITE_BYTES);
        self.gpu
            .queue
            .write_buffer(&uniforms, 0, &placed.uniforms(canvas));
        let pipeline = if placed.multiply {
            &self.pipelines.multiply
        } else {
            &self.pipelines.sprite
        };
        let texture = view(&placed.texture);
        let entry = |binding, resource| wgpu::BindGroupEntry { binding, resource };
        let bind = self.gpu.bind(
            pipeline,
            &[
                entry(5, uniforms.as_entire_binding()),
                entry(6, wgpu::BindingResource::TextureView(&texture)),
            ],
        );
        Draw::Sprite {
            bind,
            multiply: placed.multiply,
        }
    }

    pub fn finish(&mut self) -> Result<Option<OutputFrame>, ComposeError> {
        self.ring.finish(&self.gpu)
    }

    fn layout(&self, format: FrameFormat, size: (u32, u32)) -> Result<Layout, ComposeError> {
        let (width, height) = size;
        let bad = ComposeError::BadSize { width, height };
        let sides = 1..=self.gpu.limits.max_texture_dimension_2d;
        if !sides.contains(&width) || !sides.contains(&height) {
            return Err(bad);
        }
        let layout = Layout::new(format, width, height);
        if layout.size > self.gpu.limits.max_buffer_size {
            return Err(bad);
        }
        Ok(layout)
    }
}

impl Pipelines {
    fn new(gpu: &Gpu) -> Self {
        let module = gpu
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: None,
                source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
            });
        let pipeline = |vertex, fragment, topology, format, blend| {
            gpu.device
                .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some(fragment),
                    layout: None,
                    vertex: wgpu::VertexState {
                        module: &module,
                        entry_point: Some(vertex),
                        compilation_options: Default::default(),
                        buffers: &[],
                    },
                    primitive: wgpu::PrimitiveState {
                        topology,
                        ..Default::default()
                    },
                    depth_stencil: None,
                    multisample: Default::default(),
                    fragment: Some(wgpu::FragmentState {
                        module: &module,
                        entry_point: Some(fragment),
                        compilation_options: Default::default(),
                        targets: &[Some(wgpu::ColorTargetState {
                            format,
                            blend,
                            write_mask: wgpu::ColorWrites::ALL,
                        })],
                    }),
                    multiview_mask: None,
                    cache: None,
                })
        };
        let full = |fragment, format| {
            let triangle = wgpu::PrimitiveTopology::TriangleList;
            pipeline("vs_full", fragment, triangle, format, None)
        };
        let quad = |vertex, fragment, blend| {
            let strip = wgpu::PrimitiveTopology::TriangleStrip;
            pipeline(vertex, fragment, strip, CANVAS, Some(blend))
        };
        let over = wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING;
        let multiply = wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::Dst,
                ..over.color
            },
            ..over
        };
        Self {
            background: full("fs_background", CANVAS),
            layer: quad("vs_layer", "fs_layer", over),
            sprite: quad("vs_sprite", "fs_sprite", over),
            multiply: quad("vs_sprite", "fs_sprite", multiply),
            luma: full("fs_luma", wgpu::TextureFormat::R8Unorm),
            chroma: full("fs_chroma", wgpu::TextureFormat::Rg8Unorm),
            sampler: gpu.device.create_sampler(&wgpu::SamplerDescriptor {
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            }),
        }
    }
}

fn load_slot(
    gpu: &Gpu,
    pipelines: &Pipelines,
    slots: &mut Vec<LayerSlot>,
    index: usize,
    image: &Nv12<'_>,
    uniforms: &[u8; LAYER_BYTES],
) {
    let size = (image.width, image.height);
    if slots.get(index).is_none_or(|s| s.size != size) {
        let slot = LayerSlot::new(gpu, pipelines, image);
        slots.truncate(index);
        slots.push(slot);
    }
    let slot = &slots[index];
    gpu.upload(&slot.luma, image.luma, image.luma_stride);
    gpu.upload(&slot.chroma, image.chroma, image.chroma_stride);
    gpu.queue.write_buffer(&slot.uniforms, 0, uniforms);
}

impl LayerSlot {
    fn new(gpu: &Gpu, pipelines: &Pipelines, image: &Nv12<'_>) -> Self {
        let size = (image.width, image.height);
        let luma = gpu.sampled(size, wgpu::TextureFormat::R8Unorm);
        let chroma = gpu.sampled(image.chroma_size(), wgpu::TextureFormat::Rg8Unorm);
        let uniforms = gpu.uniforms(LAYER_BYTES);
        let entry = |binding, resource| wgpu::BindGroupEntry { binding, resource };
        let bind = gpu.bind(
            &pipelines.layer,
            &[
                entry(1, uniforms.as_entire_binding()),
                entry(2, wgpu::BindingResource::TextureView(&view(&luma))),
                entry(3, wgpu::BindingResource::TextureView(&view(&chroma))),
                entry(4, wgpu::BindingResource::Sampler(&pipelines.sampler)),
            ],
        );
        Self {
            size,
            luma,
            chroma,
            uniforms,
            bind,
        }
    }
}

impl Canvas {
    fn new(gpu: &Gpu, pipelines: &Pipelines, size: (u32, u32)) -> Self {
        let target = |size, format, extra| {
            let usage = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC;
            gpu.texture(size, format, usage | extra)
        };
        let none = wgpu::TextureUsages::empty();
        let page = target(size, CANVAS, wgpu::TextureUsages::TEXTURE_BINDING);
        let half = (size.0.div_ceil(2), size.1.div_ceil(2));
        let page_view = view(&page);
        let read_page = |pipeline| {
            gpu.bind(
                pipeline,
                &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&page_view),
                }],
            )
        };
        Self {
            size,
            luma: target(size, wgpu::TextureFormat::R8Unorm, none),
            chroma: target(half, wgpu::TextureFormat::Rg8Unorm, none),
            luma_bind: read_page(&pipelines.luma),
            chroma_bind: read_page(&pipelines.chroma),
            page,
        }
    }

    fn split(&self, encoder: &mut wgpu::CommandEncoder, pipelines: &Pipelines) {
        for (target, pipeline, bind) in [
            (&self.luma, &pipelines.luma, &self.luma_bind),
            (&self.chroma, &pipelines.chroma, &self.chroma_bind),
        ] {
            let mut pass = begin(encoder, target);
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, bind, &[]);
            pass.draw(0..3, 0..1);
        }
    }
}

fn begin<'e>(
    encoder: &'e mut wgpu::CommandEncoder,
    target: &wgpu::Texture,
) -> wgpu::RenderPass<'e> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: None,
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: &view(target),
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
        multiview_mask: None,
    })
}

const _: () = {
    const fn movable_to_a_thread<T: Send + 'static>() {}
    movable_to_a_thread::<Compositor>();
};

#[cfg(test)]
mod tests {
    use super::*;
    use es_model::background::{BackgroundColor, BackgroundStyle};

    #[test]
    fn a_texture_the_gpu_refused_is_an_error_once_and_is_made_again() {
        let Ok(mut compositor) = Compositor::new() else {
            eprintln!("skipped: no usable GPU");
            return;
        };
        let plan = FramePlan {
            width: 8,
            height: 8,
            background: BackgroundStyle::Solid(BackgroundColor::custom(1.0, 0.0, 0.0)),
            ..FramePlan::default()
        };
        let red = [0, 0, 255, 255].repeat(64);
        let draw = |compositor: &mut Compositor| {
            compositor.submit(&plan, &[], FrameFormat::Bgra)?;
            compositor.finish()
        };
        let frame = draw(&mut compositor).expect("drawn").expect("a frame");
        assert_eq!(frame.data, red);

        let usage = wgpu::TextureUsages::RENDER_ATTACHMENT;
        let refused = compositor.gpu.texture((u32::MAX, 8), CANVAS, usage);
        compositor.canvas.as_mut().expect("a canvas").page = refused;
        let failed = draw(&mut compositor);
        assert!(matches!(failed, Err(ComposeError::Gpu(_))), "{failed:?}");
        assert_eq!(compositor.in_flight(), 0);
        let frame = draw(&mut compositor).expect("drawn").expect("a frame");
        assert_eq!(frame.data, red);
    }

    #[test]
    fn a_lost_device_is_an_error_and_a_new_compositor_works() {
        let Ok(mut compositor) = Compositor::new() else {
            eprintln!("skipped: no usable GPU");
            return;
        };
        let plan = FramePlan {
            width: 64,
            height: 64,
            ..FramePlan::default()
        };
        compositor
            .submit(&plan, &[], FrameFormat::Bgra)
            .expect("the device works");
        compositor.gpu.device.destroy();
        for _ in 0..2 {
            let finished = compositor.finish();
            assert!(
                matches!(finished, Err(ComposeError::DeviceLost(_)) | Ok(None)),
                "{finished:?}"
            );
            let submitted = compositor.submit(&plan, &[], FrameFormat::Nv12);
            assert!(
                matches!(submitted, Err(ComposeError::DeviceLost(_))),
                "{submitted:?}"
            );
        }
        assert_eq!(compositor.in_flight(), 0);

        let mut compositor = Compositor::new().expect("a second device");
        compositor
            .submit(&plan, &[], FrameFormat::Bgra)
            .expect("the new device works");
        let frame = compositor.finish().expect("finished").expect("a frame");
        assert_eq!(frame.data, [0, 0, 0, 255].repeat(64 * 64));
    }
}
