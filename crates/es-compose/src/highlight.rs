use crate::clip::Clip;
use crate::error::ComposeError;
use crate::gpu::Gpu;
use crate::pipelines::Pipelines;
use es_model::studio::HighlightLayer;

const MOST_BOXES: usize = 64;

pub(crate) fn bind(
    gpu: &Gpu,
    pipelines: &Pipelines,
    layer: &HighlightLayer,
    clip: Option<Clip>,
    (width, height): (u32, u32),
) -> Result<Option<wgpu::BindGroup>, ComposeError> {
    let boxes = &layer.rects;
    if boxes.len() > MOST_BOXES {
        return Err(ComposeError::Unsupported("more than 64 highlighted boxes"));
    }
    if !layer.dim.is_finite() || !boxes.iter().all(|r| r.is_finite()) {
        return Err(ComposeError::NotFinite);
    }
    let dim = layer.dim.clamp(0.0, 1.0);
    if dim == 0.0 {
        return Ok(None);
    }
    let (card, radius) = Clip::uniform(clip);
    let mut rows = vec![
        [width.into(), height.into(), dim, boxes.len() as f64],
        card,
        [radius, 0.0, 0.0, 0.0],
    ];
    rows.extend(
        boxes
            .iter()
            .map(|r| r.abs())
            .map(|r| [r.x0, r.y0, r.x1, r.y1]),
    );
    rows.resize(3 + MOST_BOXES, [0.0; 4]);
    let uniforms = gpu.uniform_rows(&rows);
    let entry = wgpu::BindGroupEntry {
        binding: 9,
        resource: uniforms.as_entire_binding(),
    };
    Ok(Some(gpu.bind(&pipelines.highlight, &[entry])))
}
