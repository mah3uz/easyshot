use crate::clip::Clip;
use crate::error::ComposeError;
use crate::gpu::Gpu;
use crate::pipelines::Pipelines;
use es_model::studio::RippleLayer;

pub(crate) fn bind(
    gpu: &Gpu,
    pipelines: &Pipelines,
    layer: &RippleLayer,
    clip: Option<Clip>,
    (width, height): (u32, u32),
) -> Result<Option<wgpu::BindGroup>, ComposeError> {
    let (at, color) = (layer.center, layer.color);
    let [r, g, b, a] = [color.r, color.g, color.b, color.a].map(f64::from);
    let numbers = [at.x, at.y, layer.radius, layer.opacity, r, g, b, a];
    if !numbers.iter().all(|v| v.is_finite()) {
        return Err(ComposeError::NotFinite);
    }
    if layer.radius <= 0.0 || layer.opacity <= 0.0 {
        return Ok(None);
    }
    let (card, card_radius) = Clip::uniform(clip);
    let uniforms = gpu.uniform_rows(&[
        [width.into(), height.into(), at.x, at.y],
        [r, g, b, a * layer.opacity.min(1.0)],
        card,
        [card_radius, layer.radius, 0.0, 0.0],
    ]);
    let entry = wgpu::BindGroupEntry {
        binding: 10,
        resource: uniforms.as_entire_binding(),
    };
    Ok(Some(gpu.bind(&pipelines.ripple, &[entry])))
}
