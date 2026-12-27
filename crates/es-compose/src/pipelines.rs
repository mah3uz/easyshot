use crate::gpu::{Gpu, view};

pub(crate) const CANVAS: wgpu::TextureFormat = wgpu::TextureFormat::Bgra8Unorm;
pub(crate) const WORK: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

pub(crate) struct Pipelines {
    pub background: wgpu::RenderPipeline,
    pub layer: wgpu::RenderPipeline,
    pub sprite: wgpu::RenderPipeline,
    pub multiply: wgpu::RenderPipeline,
    pub luma: wgpu::RenderPipeline,
    pub chroma: wgpu::RenderPipeline,
    pub shrink: wgpu::RenderPipeline,
    pub blur_across: wgpu::RenderPipeline,
    pub blur_down: wgpu::RenderPipeline,
    pub mask: wgpu::RenderPipeline,
    pub highlight: wgpu::RenderPipeline,
    pub ripple: wgpu::RenderPipeline,
    pub sampler: wgpu::Sampler,
}

impl Pipelines {
    pub fn new(gpu: &Gpu) -> Self {
        let module = gpu
            .device
            .create_shader_module(wgpu::ShaderModuleDescriptor {
                label: None,
                source: wgpu::ShaderSource::Wgsl(
                    concat!(include_str!("shader.wgsl"), include_str!("effects.wgsl")).into(),
                ),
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
            shrink: full("fs_shrink", WORK),
            blur_across: full("fs_blur_across", WORK),
            blur_down: full("fs_blur_down", WORK),
            mask: quad("vs_mask", "fs_mask", over),
            highlight: quad("vs_highlight", "fs_highlight", over),
            ripple: quad("vs_ripple", "fs_ripple", over),
            sampler: gpu.device.create_sampler(&wgpu::SamplerDescriptor {
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            }),
        }
    }

    pub fn begin<'e>(
        encoder: &'e mut wgpu::CommandEncoder,
        target: &wgpu::Texture,
        load: wgpu::LoadOp<wgpu::Color>,
    ) -> wgpu::RenderPass<'e> {
        encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: None,
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view(target),
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        })
    }
}
