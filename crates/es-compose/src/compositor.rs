use crate::background::Background;
use crate::clip::Clip;
use crate::cursor::CursorPicture;
use crate::error::ComposeError;
use crate::gpu::{Gpu, view};
use crate::highlight;
use crate::masks::{Mask, Workspace};
use crate::picture::{Nv12, Picture};
use crate::pipelines::{CANVAS, Pipelines};
use crate::readback::{FrameFormat, Layout, OutputFrame, RING, Ring};
use crate::ripple;
use crate::scene::{LAYER_BYTES, Step, draw_order, layer_uniforms};
use crate::self_test;
use crate::sprites::{Placed, SPRITE_BYTES, Sprites, image_scale};
use es_model::studio::FramePlan;
use es_render::picture::PictureProblem;
use std::path::PathBuf;

pub struct Compositor {
    gpu: Gpu,
    pipelines: Pipelines,
    background: Background,
    sprites: Sprites,
    slots: Vec<LayerSlot>,
    canvas: Option<Canvas>,
    workspace: Option<Workspace>,
    ring: Ring,
    leaves_out: bool,
    left_out: Vec<(PathBuf, PictureProblem)>,
}

enum Draw {
    Background(wgpu::BindGroup),
    Video(usize),
    Sprite {
        bind: wgpu::BindGroup,
        multiply: bool,
    },
    Mask(Mask),
    Highlight(wgpu::BindGroup),
    Ripple(wgpu::BindGroup),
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
            workspace: None,
            ring: Ring::default(),
            leaves_out: false,
            left_out: Vec::new(),
        })
    }

    pub fn leaving_out_pictures(self) -> Self {
        Self {
            leaves_out: true,
            ..self
        }
    }

    pub fn left_out(&self) -> &[(PathBuf, PictureProblem)] {
        &self.left_out
    }

    fn or_left_out(
        &mut self,
        placed: Result<Option<Placed>, ComposeError>,
    ) -> Result<Option<Placed>, ComposeError> {
        match placed {
            Err(ComposeError::Picture { path, why }) if self.leaves_out => {
                self.left_out.push((path, why));
                Ok(None)
            }
            placed => placed,
        }
    }

    pub fn in_flight(&self) -> usize {
        self.ring.in_flight()
    }

    pub fn submit(
        &mut self,
        plan: &FramePlan,
        pictures: &[Picture<'_>],
        cursors: &[CursorPicture<'_>],
        format: FrameFormat,
    ) -> Result<(), ComposeError> {
        let submitted = self.try_submit(plan, pictures, cursors, format);
        if matches!(submitted, Err(ComposeError::Gpu(_))) {
            // A texture the GPU refused must not be drawn with again.
            self.background.forget();
            self.sprites.forget();
            self.slots.clear();
            self.canvas = None;
            self.workspace = None;
        }
        submitted
    }

    fn try_submit(
        &mut self,
        plan: &FramePlan,
        pictures: &[Picture<'_>],
        cursors: &[CursorPicture<'_>],
        format: FrameFormat,
    ) -> Result<(), ComposeError> {
        if self.ring.in_flight() == RING {
            return Err(ComposeError::RingFull(RING));
        }
        let steps = draw_order(plan)?;
        let size = (plan.width, plan.height);
        let layout = self.layout(format, size)?;

        if self.canvas.as_ref().is_none_or(|c| c.size != size) {
            self.canvas = Some(Canvas::new(&self.gpu, &self.pipelines, size));
        }
        if !plan.masks.is_empty() && self.workspace.as_ref().is_none_or(|w| !w.fits(size)) {
            self.workspace = Some(Workspace::new(&self.gpu, size));
        }

        let clip = Clip::to_zoomed(plan.screen.last());
        let card = Clip::to_card(&plan.screen);
        let image_scale = image_scale(plan);
        self.left_out.clear();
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
                Step::Mask(layer) => {
                    if let (Some(canvas), Some(workspace)) = (&self.canvas, &self.workspace) {
                        let mask = Mask::new(
                            &self.gpu,
                            &self.pipelines,
                            &canvas.page,
                            workspace,
                            layer,
                            plan,
                        )?;
                        draws.extend(mask.map(Draw::Mask));
                    }
                }
                Step::Highlight(layer) => {
                    let bind = highlight::bind(&self.gpu, &self.pipelines, layer, card, size)?;
                    draws.extend(bind.map(Draw::Highlight));
                }
                Step::Annotation(layer) => {
                    let placed = self.sprites.annotation(&self.gpu, layer, clip)?;
                    draws.extend(placed.map(|p| self.sprite(&p, size)));
                }
                Step::Ripple(layer) => {
                    let bind = ripple::bind(&self.gpu, &self.pipelines, layer, card, size)?;
                    draws.extend(bind.map(Draw::Ripple));
                }
                Step::Cursor(layer) => {
                    let placed = self.sprites.cursor(&self.gpu, layer, cursors)?;
                    draws.extend(placed.map(|p| self.sprite(&p, size)));
                }
                Step::Keys(layer) => {
                    let placed = self.sprites.keys(&self.gpu, layer, plan.width)?;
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
                Step::Image(layer) => {
                    let placed = self.sprites.image(&self.gpu, layer, image_scale, size);
                    let placed = self.or_left_out(placed)?;
                    draws.extend(placed.map(|p| self.sprite(&p, size)));
                }
                Step::Watermark(layer) => {
                    let placed = self.sprites.watermark(&self.gpu, layer);
                    let placed = self.or_left_out(placed)?;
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

        let Some(canvas) = &self.canvas else {
            return Ok(());
        };
        let mut encoder = self.gpu.device.create_command_encoder(&Default::default());
        self.paint(&mut encoder, canvas, &draws);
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

    fn paint(&self, encoder: &mut wgpu::CommandEncoder, canvas: &Canvas, draws: &[Draw]) {
        let pipelines = &self.pipelines;
        let clear = wgpu::LoadOp::Clear(wgpu::Color::BLACK);
        let mut pass = Pipelines::begin(encoder, &canvas.page, clear).forget_lifetime();
        for draw in draws {
            if let (Draw::Mask(mask), Some(workspace)) = (draw, &self.workspace) {
                drop(pass);
                mask.prepare(encoder, pipelines, workspace);
                pass =
                    Pipelines::begin(encoder, &canvas.page, wgpu::LoadOp::Load).forget_lifetime();
            }
            let (pipeline, bind, corners) = match draw {
                Draw::Background(bind) => (&pipelines.background, bind, 3),
                Draw::Video(slot) => (&pipelines.layer, &self.slots[*slot].bind, 4),
                Draw::Sprite { bind, multiply } if *multiply => (&pipelines.multiply, bind, 4),
                Draw::Sprite { bind, .. } => (&pipelines.sprite, bind, 4),
                Draw::Mask(mask) => (&pipelines.mask, &mask.place, 4),
                Draw::Highlight(bind) => (&pipelines.highlight, bind, 4),
                Draw::Ripple(bind) => (&pipelines.ripple, bind, 4),
            };
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, bind, &[]);
            pass.draw(0..corners, 0..1);
        }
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
            let clear = wgpu::LoadOp::Clear(wgpu::Color::BLACK);
            let mut pass = Pipelines::begin(encoder, target, clear);
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, bind, &[]);
            pass.draw(0..3, 0..1);
        }
    }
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
            compositor.submit(&plan, &[], &[], FrameFormat::Bgra)?;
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
            .submit(&plan, &[], &[], FrameFormat::Bgra)
            .expect("the device works");
        compositor.gpu.device.destroy();
        for _ in 0..2 {
            let finished = compositor.finish();
            assert!(
                matches!(finished, Err(ComposeError::DeviceLost(_)) | Ok(None)),
                "{finished:?}"
            );
            let submitted = compositor.submit(&plan, &[], &[], FrameFormat::Nv12);
            assert!(
                matches!(submitted, Err(ComposeError::DeviceLost(_))),
                "{submitted:?}"
            );
        }
        assert_eq!(compositor.in_flight(), 0);

        let mut compositor = Compositor::new().expect("a second device");
        compositor
            .submit(&plan, &[], &[], FrameFormat::Bgra)
            .expect("the new device works");
        let frame = compositor.finish().expect("finished").expect("a frame");
        assert_eq!(frame.data, [0, 0, 0, 255].repeat(64 * 64));
    }
}
