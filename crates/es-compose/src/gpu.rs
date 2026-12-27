use crate::error::ComposeError;
use futures::executor::block_on;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

const PATIENCE: Duration = Duration::from_secs(10);

#[derive(Default)]
struct Faults {
    lost: Option<String>,
    error: Option<String>,
}

pub(crate) struct Gpu {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub limits: wgpu::Limits,
    faults: Arc<Mutex<Faults>>,
}

impl Gpu {
    pub fn open(backend: wgpu::Backends) -> Result<Self, ComposeError> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: backend,
            flags: wgpu::InstanceFlags::empty(),
            memory_budget_thresholds: Default::default(),
            backend_options: Default::default(),
            display: None,
        });
        let adapter = block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            ..Default::default()
        }))
        .map_err(|e| ComposeError::NoAdapter(e.to_string()))?;
        let limits = wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits());
        let (device, queue) = block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("compose"),
            required_features: wgpu::Features::empty(),
            required_limits: limits.clone(),
            experimental_features: wgpu::ExperimentalFeatures::disabled(),
            memory_hints: wgpu::MemoryHints::Performance,
            trace: wgpu::Trace::Off,
        }))
        .map_err(|e| ComposeError::NoDevice(e.to_string()))?;

        let faults = Arc::new(Mutex::new(Faults::default()));
        let sink = faults.clone();
        device.on_uncaptured_error(Arc::new(move |e: wgpu::Error| {
            let mut faults = sink.lock().unwrap_or_else(PoisonError::into_inner);
            faults.error.get_or_insert(e.to_string());
        }));
        let sink = faults.clone();
        device.set_device_lost_callback(move |reason, message| {
            let mut faults = sink.lock().unwrap_or_else(PoisonError::into_inner);
            faults
                .lost
                .get_or_insert(format!("{reason:?} {message}").trim_end().to_owned());
        });
        let info = adapter.get_info();
        tracing::info!(name = info.name, backend = ?info.backend, "compositor device");
        Ok(Self {
            device,
            queue,
            limits,
            faults,
        })
    }

    pub fn check(&self) -> Result<(), ComposeError> {
        let mut faults = self.faults.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(why) = &faults.lost {
            return Err(ComposeError::DeviceLost(why.clone()));
        }
        match faults.error.take() {
            Some(what) => Err(ComposeError::Gpu(what)),
            None => Ok(()),
        }
    }

    pub fn wait(&self, submission: wgpu::SubmissionIndex) -> Result<(), ComposeError> {
        let polled = self.or_lost(|| {
            self.device.poll(wgpu::PollType::Wait {
                submission_index: Some(submission),
                timeout: Some(PATIENCE),
            })
        })?;
        self.check()?;
        match polled {
            Ok(_) => Ok(()),
            Err(wgpu::PollError::Timeout) => Err(ComposeError::Timeout),
            Err(e) => Err(ComposeError::Gpu(e.to_string())),
        }
    }

    // wgpu panics when a poll finds the device lost, with no way to ask for an error instead.
    fn or_lost<T>(&self, poll: impl FnOnce() -> T) -> Result<T, ComposeError> {
        catch_unwind(AssertUnwindSafe(poll)).map_err(|_| {
            let mut faults = self.faults.lock().unwrap_or_else(PoisonError::into_inner);
            let why = faults
                .lost
                .get_or_insert_with(|| "the driver stopped answering".to_owned());
            ComposeError::DeviceLost(why.clone())
        })
    }

    pub fn texture(
        &self,
        (width, height): (u32, u32),
        format: wgpu::TextureFormat,
        usage: wgpu::TextureUsages,
    ) -> wgpu::Texture {
        self.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage,
            view_formats: &[],
        })
    }

    pub fn sampled(&self, size: (u32, u32), format: wgpu::TextureFormat) -> wgpu::Texture {
        let usage = wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST;
        self.texture(size, format, usage)
    }

    pub fn upload(&self, texture: &wgpu::Texture, data: &[u8], stride: u32) {
        self.queue.write_texture(
            texture.as_image_copy(),
            data,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(stride),
                rows_per_image: None,
            },
            texture.size(),
        );
    }

    pub fn uniforms(&self, size: usize) -> wgpu::Buffer {
        self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: size as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    pub fn uniform_rows(&self, rows: &[[f64; 4]]) -> wgpu::Buffer {
        let numbers = rows.as_flattened().iter();
        let bytes: Vec<u8> = numbers.flat_map(|v| (*v as f32).to_ne_bytes()).collect();
        let buffer = self.uniforms(bytes.len());
        self.queue.write_buffer(&buffer, 0, &bytes);
        buffer
    }

    pub fn bind(
        &self,
        pipeline: &wgpu::RenderPipeline,
        entries: &[wgpu::BindGroupEntry<'_>],
    ) -> wgpu::BindGroup {
        self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries,
        })
    }
}

pub(crate) fn view(texture: &wgpu::Texture) -> wgpu::TextureView {
    texture.create_view(&Default::default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_panic_while_polling_reads_as_a_lost_device_from_then_on() {
        let Ok(gpu) = Gpu::open(wgpu::Backends::VULKAN) else {
            eprintln!("skipped: no Vulkan device");
            return;
        };
        let polled = gpu.or_lost(|| panic!("Error in Device::poll: device lost"));
        assert!(matches!(polled, Err::<(), _>(ComposeError::DeviceLost(_))));
        assert!(matches!(gpu.check(), Err(ComposeError::DeviceLost(_))));
    }
}
