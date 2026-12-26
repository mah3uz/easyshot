use crate::error::ComposeError;
use crate::gpu::Gpu;
use std::collections::VecDeque;
use std::sync::mpsc;

pub const RING: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameFormat {
    Bgra,
    Nv12,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutputFrame {
    pub width: u32,
    pub height: u32,
    pub format: FrameFormat,
    pub data: Vec<u8>,
}

#[derive(Clone, Copy)]
pub(crate) struct Plane {
    offset: u64,
    row: u32,
    padded: u32,
    rows: u32,
}

pub(crate) struct Layout {
    pub planes: Vec<Plane>,
    pub size: u64,
}

impl Layout {
    pub fn new(format: FrameFormat, width: u32, height: u32) -> Self {
        let rows = match format {
            FrameFormat::Bgra => vec![(width * 4, height)],
            FrameFormat::Nv12 => vec![(width, height), (width.div_ceil(2) * 2, height.div_ceil(2))],
        };
        let mut size = 0;
        let planes = rows
            .into_iter()
            .map(|(row, rows)| {
                let padded = row.next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
                let offset = size;
                size += u64::from(padded) * u64::from(rows);
                Plane {
                    offset,
                    row,
                    padded,
                    rows,
                }
            })
            .collect();
        Self { planes, size }
    }

    fn unpad(&self, mapped: &[u8]) -> Vec<u8> {
        let bytes = |p: &Plane| p.row as usize * p.rows as usize;
        let mut out = Vec::with_capacity(self.planes.iter().map(bytes).sum());
        for p in &self.planes {
            let plane = &mapped[p.offset as usize..][..p.padded as usize * p.rows as usize];
            if p.padded == p.row {
                out.extend_from_slice(plane);
            } else {
                for row in plane.chunks_exact(p.padded as usize) {
                    out.extend_from_slice(&row[..p.row as usize]);
                }
            }
        }
        out
    }
}

struct Pending {
    buffer: wgpu::Buffer,
    layout: Layout,
    width: u32,
    height: u32,
    format: FrameFormat,
    submission: wgpu::SubmissionIndex,
    mapped: mpsc::Receiver<Result<(), wgpu::BufferAsyncError>>,
}

#[derive(Default)]
pub(crate) struct Ring {
    pending: VecDeque<Pending>,
    idle: Vec<wgpu::Buffer>,
}

impl Ring {
    pub fn in_flight(&self) -> usize {
        self.pending.len()
    }

    pub fn submit(
        &mut self,
        gpu: &Gpu,
        mut encoder: wgpu::CommandEncoder,
        sources: &[&wgpu::Texture],
        layout: Layout,
        format: FrameFormat,
    ) -> Result<(), ComposeError> {
        let buffer = self
            .idle
            .pop()
            .filter(|b| b.size() == layout.size)
            .unwrap_or_else(|| {
                gpu.device.create_buffer(&wgpu::BufferDescriptor {
                    label: None,
                    size: layout.size,
                    usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                })
            });
        for (texture, plane) in sources.iter().zip(&layout.planes) {
            encoder.copy_texture_to_buffer(
                texture.as_image_copy(),
                wgpu::TexelCopyBufferInfo {
                    buffer: &buffer,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: plane.offset,
                        bytes_per_row: Some(plane.padded),
                        rows_per_image: None,
                    },
                },
                texture.size(),
            );
        }
        let submission = gpu.queue.submit([encoder.finish()]);
        gpu.check()?;
        let (tx, mapped) = mpsc::channel();
        buffer.map_async(wgpu::MapMode::Read, .., move |result| {
            let _ = tx.send(result);
        });
        gpu.check()?;
        self.pending.push_back(Pending {
            buffer,
            width: sources[0].width(),
            height: sources[0].height(),
            layout,
            format,
            submission,
            mapped,
        });
        Ok(())
    }

    /// The oldest frame leaves the ring even when it failed, so later results keep their order.
    pub fn finish(&mut self, gpu: &Gpu) -> Result<Option<OutputFrame>, ComposeError> {
        let Some(p) = self.pending.pop_front() else {
            return Ok(None);
        };
        gpu.wait(p.submission)?;
        match p.mapped.try_recv() {
            Ok(Ok(())) => {}
            Ok(Err(e)) => return Err(ComposeError::Gpu(e.to_string())),
            Err(e) => return Err(ComposeError::Gpu(e.to_string())),
        }
        let data = {
            let bytes = p
                .buffer
                .get_mapped_range(..)
                .map_err(|e| ComposeError::Gpu(e.to_string()))?;
            p.layout.unpad(&bytes)
        };
        p.buffer.unmap();
        gpu.check()?;
        self.idle.push(p.buffer);
        Ok(Some(OutputFrame {
            width: p.width,
            height: p.height,
            format: p.format,
            data,
        }))
    }
}
