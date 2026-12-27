use crate::clip::Clip;
use crate::error::ComposeError;
use crate::gpu::{Gpu, view};
use crate::pipelines::{Pipelines, WORK};
use crate::scene::unit;
use crate::smear::Smear;
use es_geom::Rect;
use es_model::studio::{FramePlan, MaskLayer, MaskPaint};
use es_render::effects::{effective_block, effective_sigma};

/// A blur is worked out on a smaller picture, where it still spreads over at least this many pixels.
const LEAST_SPREAD: f64 = 3.0;
/// What making the picture smaller and larger again blurs by itself, as a variance.
const OWN_SPREAD: f64 = 0.25;

pub(crate) struct Mask {
    shrink: wgpu::BindGroup,
    blur: Option<[wgpu::BindGroup; 2]>,
    pub place: wgpu::BindGroup,
    cells: [u32; 2],
}

pub(crate) struct Workspace {
    page: (u32, u32),
    textures: [wgpu::Texture; 2],
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Grid {
    from: [f64; 2],
    cell: [f64; 2],
    cells: [u32; 2],
    keep: Rect,
    hidden: Rect,
    spread: Option<f64>,
}

impl Workspace {
    pub fn new(gpu: &Gpu, page: (u32, u32)) -> Self {
        let size = (page.0 + 2, page.1 + 2);
        let usage = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
        let texture = || gpu.texture(size, WORK, usage);
        Self {
            page,
            textures: [texture(), texture()],
        }
    }

    pub fn fits(&self, page: (u32, u32)) -> bool {
        self.page == page
    }
}

impl Mask {
    pub fn new(
        gpu: &Gpu,
        pipelines: &Pipelines,
        page: &wgpu::Texture,
        workspace: &Workspace,
        layer: &MaskLayer,
        plan: &FramePlan,
    ) -> Result<Option<Self>, ComposeError> {
        let Some(grid) = Grid::new(layer, plan)? else {
            return Ok(None);
        };
        let Grid {
            from,
            cell,
            cells,
            keep,
            hidden: rect,
            spread,
        } = grid;
        let (card, radius) = Clip::uniform(Clip::to_card(&plan.screen));
        let uniforms = gpu.uniform_rows(&[
            [plan.width.into(), plan.height.into(), from[0], from[1]],
            [cell[0], cell[1], cells[0].into(), cells[1].into()],
            [keep.x0, keep.y0, keep.x1, keep.y1],
            [rect.x0, rect.y0, rect.x1, rect.y1],
            card,
            [radius, spread.unwrap_or(0.0), 0.0, 0.0],
        ]);
        let page = view(page);
        let [first, second] = workspace.textures.each_ref().map(view);
        let entry = |binding, resource| wgpu::BindGroupEntry { binding, resource };
        let read = |pipeline, source| {
            gpu.bind(
                pipeline,
                &[
                    entry(7, uniforms.as_entire_binding()),
                    entry(8, wgpu::BindingResource::TextureView(source)),
                ],
            )
        };
        Ok(Some(Self {
            shrink: read(&pipelines.shrink, &page),
            blur: spread.map(|_| {
                [
                    read(&pipelines.blur_across, &first),
                    read(&pipelines.blur_down, &second),
                ]
            }),
            place: gpu.bind(
                &pipelines.mask,
                &[
                    entry(4, wgpu::BindingResource::Sampler(&pipelines.sampler)),
                    entry(7, uniforms.as_entire_binding()),
                    entry(8, wgpu::BindingResource::TextureView(&first)),
                ],
            ),
            cells,
        }))
    }

    pub fn prepare(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        pipelines: &Pipelines,
        workspace: &Workspace,
    ) {
        let [first, second] = &workspace.textures;
        let mut passes = vec![(first, &pipelines.shrink, &self.shrink)];
        if let Some([across, down]) = &self.blur {
            passes.push((second, &pipelines.blur_across, across));
            passes.push((first, &pipelines.blur_down, down));
        }
        let [width, height] = self.cells;
        for (target, pipeline, bind) in passes {
            let mut pass = Pipelines::begin(encoder, target, wgpu::LoadOp::Load);
            pass.set_viewport(0.0, 0.0, width as f32, height as f32, 0.0, 1.0);
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, bind, &[]);
            pass.draw(0..3, 0..1);
        }
    }
}

impl Grid {
    fn new(layer: &MaskLayer, plan: &FramePlan) -> Result<Option<Self>, ComposeError> {
        let (clip, unit) = (Clip::to_card(&plan.screen), unit(plan));
        let rect = layer.rect.abs();
        let (MaskPaint::Blur { radius: strength } | MaskPaint::Pixelate { block: strength }) =
            layer.paint;
        if !layer.rect.is_finite() || !strength.is_finite() || !unit.is_finite() {
            return Err(ComposeError::NotFinite);
        }
        let page = Rect::new(0.0, 0.0, plan.width.into(), plan.height.into());
        let card = clip.map_or(page, |c| c.rect.expand().intersect(page));
        // Motion blur carries what is under the mask past its edge.
        let mut hidden = rect;
        for screen in &plan.screen {
            let [across, down] = Smear::new(screen.blur, rect)?.reach;
            hidden = hidden.union(rect.inflate(across, down));
        }
        // A pixel the mask touches only in part is hidden whole, and the next one fades out.
        let shown = hidden.inflate(1.0, 1.0).intersect(card);
        if rect.is_zero_area() || shown.is_zero_area() {
            return Ok(None);
        }
        let whole = clip.map_or(page, |c| {
            let r = c.rect;
            Rect::new(r.x0.ceil(), r.y0.ceil(), r.x1.floor(), r.y1.floor()).intersect(page)
        });
        let keep = if whole.is_zero_area() { card } else { whole };
        let short = rect.width().min(rect.height());
        Ok(Some(match layer.paint {
            MaskPaint::Blur { radius } => {
                let sigma = radius.max(effective_sigma(0.0, short, unit)).max(1.0);
                let shrink = (sigma / LEAST_SPREAD).log2().floor().max(0.0).exp2();
                let own = if shrink > 1.0 { OWN_SPREAD } else { 0.0 };
                let area = shown.inflate(sigma * 3.0, sigma * 3.0).intersect(keep);
                let start = |at: f64| (at / shrink).floor() * shrink;
                let from = [start(area.x0), start(area.y0)];
                let cells = |from: f64, to: f64| ((to - from) / shrink).ceil().max(1.0) as u32;
                Self {
                    from,
                    cell: [shrink; 2],
                    cells: [cells(from[0], area.x1), cells(from[1], area.y1)],
                    keep,
                    hidden,
                    spread: Some(((sigma / shrink).powi(2) - own).sqrt()),
                }
            }
            MaskPaint::Pixelate { block } => {
                let block = block.max(effective_block(0.0, short, unit)).max(1.0);
                let side = |start: f64, length: f64, from: f64, to: f64| {
                    // Without the excess, rounding drops a block now and then while a zoom scales both.
                    let count = (length / block + 1e-3).floor().max(1.0);
                    let cell = length / count;
                    let first = ((from - start) / cell).floor().clamp(0.0, count - 1.0);
                    let end = ((to - start) / cell).ceil().clamp(first + 1.0, count);
                    (start + first * cell, cell, (end - first) as u32)
                };
                let across = side(rect.x0, rect.width(), shown.x0, shown.x1);
                let down = side(rect.y0, rect.height(), shown.y0, shown.y1);
                Self {
                    from: [across.0, down.0],
                    cell: [across.1, down.1],
                    cells: [across.2, down.2],
                    keep,
                    hidden,
                    spread: None,
                }
            }
        }))
    }
}
