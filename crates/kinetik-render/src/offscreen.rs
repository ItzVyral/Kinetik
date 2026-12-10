//! Exécution des rendus hors écran d'une image (calques floutés) : rendu Vello de la zone,
//! flou gaussien séparable en compute (`blur.wgsl`, `blur_v.wgsl`), puis substitution de la
//! texture floutée à l'image que la scène principale dessine (`Renderer::override_image`).

use crate::gpu::GpuError;
use crate::scene::{Frame, Offscreen};
use vello::peniko::Color as PenikoColor;
use vello::{AaConfig, RenderParams, Renderer, wgpu};

/// Textures d'un rendu hors écran, réutilisées d'une image à l'autre.
struct Slot {
    width: u32,
    height: u32,
    /// Sortie de Vello (RGBA8 non prémultiplié).
    target: wgpu::TextureView,
    /// Après la passe horizontale (RGBA16F prémultiplié).
    mid: wgpu::TextureView,
    /// Résultat (RGBA8 non prémultiplié), copié par Vello dans son atlas d'images.
    out: wgpu::Texture,
    out_view: wgpu::TextureView,
}

pub(crate) struct Blur {
    horizontal: wgpu::ComputePipeline,
    vertical: wgpu::ComputePipeline,
    slots: Vec<Slot>,
}

fn pipeline(device: &wgpu::Device, source: &str, entry: &str) -> wgpu::ComputePipeline {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(entry),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some(entry),
        layout: None,
        module: &module,
        entry_point: Some(entry),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    })
}

fn texture(
    device: &wgpu::Device,
    (width, height): (u32, u32),
    format: wgpu::TextureFormat,
    usage: wgpu::TextureUsages,
) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("kinetik-offscreen"),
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

/// Rayon du noyau (3σ) ; 0 = pas de flou sur cet axe.
fn radius(sigma: f64) -> i32 {
    if sigma > 0.1 {
        (3.0 * sigma).ceil().min(1024.0) as i32
    } else {
        0
    }
}

impl Blur {
    pub(crate) fn new(device: &wgpu::Device) -> Self {
        Self {
            horizontal: pipeline(device, include_str!("blur.wgsl"), "horizontal"),
            vertical: pipeline(device, include_str!("blur_v.wgsl"), "vertical"),
            slots: Vec::new(),
        }
    }

    fn slot(&mut self, device: &wgpu::Device, i: usize, size: (u32, u32)) -> &Slot {
        use wgpu::TextureUsages as U;
        let fits = self
            .slots
            .get(i)
            .is_some_and(|s| (s.width, s.height) == size);
        if !fits {
            let view = |t: wgpu::Texture| t.create_view(&wgpu::TextureViewDescriptor::default());
            let out = texture(
                device,
                size,
                wgpu::TextureFormat::Rgba8Unorm,
                U::STORAGE_BINDING | U::COPY_SRC,
            );
            let slot = Slot {
                width: size.0,
                height: size.1,
                target: view(texture(
                    device,
                    size,
                    wgpu::TextureFormat::Rgba8Unorm,
                    U::STORAGE_BINDING | U::TEXTURE_BINDING,
                )),
                mid: view(texture(
                    device,
                    size,
                    wgpu::TextureFormat::Rgba16Float,
                    U::STORAGE_BINDING | U::TEXTURE_BINDING,
                )),
                out_view: out.create_view(&wgpu::TextureViewDescriptor::default()),
                out,
            };
            if i < self.slots.len() {
                self.slots[i] = slot;
            } else {
                self.slots.push(slot);
            }
        }
        &self.slots[i]
    }

    fn pass(
        &self,
        device: &wgpu::Device,
        encoder: &mut wgpu::CommandEncoder,
        pipeline: &wgpu::ComputePipeline,
        (src, dst): (&wgpu::TextureView, &wgpu::TextureView),
        params: &wgpu::Buffer,
        size: (u32, u32),
    ) {
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("kinetik-blur"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(src),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(dst),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: params.as_entire_binding(),
                },
            ],
        });
        let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &group, &[]);
        pass.dispatch_workgroups(size.0.div_ceil(16), size.1.div_ceil(16), 1);
    }

    fn params(device: &wgpu::Device, queue: &wgpu::Queue, sigma: f64) -> wgpu::Buffer {
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("kinetik-blur-params"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut bytes = [0u8; 16];
        bytes[0..4].copy_from_slice(&(sigma as f32).to_le_bytes());
        bytes[4..8].copy_from_slice(&radius(sigma).to_le_bytes());
        queue.write_buffer(&buffer, 0, &bytes);
        buffer
    }

    /// Exécute les rendus hors écran de `frame` dans l'ordre et substitue leurs textures.
    pub(crate) fn run(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        renderer: &mut Renderer,
        frame: &Frame,
    ) -> Result<(), GpuError> {
        for (i, off) in frame.offscreen.iter().enumerate() {
            let size = (off.width.max(1), off.height.max(1));
            self.slot(device, i, size);
            let slot = &self.slots[i];
            renderer
                .render_to_texture(
                    device,
                    queue,
                    &off.scene,
                    &slot.target,
                    &RenderParams {
                        base_color: PenikoColor::TRANSPARENT,
                        width: size.0,
                        height: size.1,
                        antialiasing_method: AaConfig::Area,
                    },
                )
                .map_err(|e| GpuError::Vello(e.to_string()))?;
            let (px, py) = (
                Self::params(device, queue, off.sigma.0),
                Self::params(device, queue, off.sigma.1),
            );
            let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("kinetik-blur"),
            });
            self.pass(
                device,
                &mut encoder,
                &self.horizontal,
                (&slot.target, &slot.mid),
                &px,
                size,
            );
            self.pass(
                device,
                &mut encoder,
                &self.vertical,
                (&slot.mid, &slot.out_view),
                &py,
                size,
            );
            queue.submit([encoder.finish()]);
            renderer.override_image(
                &off.image,
                Some(wgpu::TexelCopyTextureInfoBase {
                    texture: slot.out.clone(),
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                }),
            );
        }
        Ok(())
    }

    /// Retire les substitutions d'images de `frame` (après le rendu principal).
    pub(crate) fn release(renderer: &mut Renderer, frame: &Frame) {
        for off in &frame.offscreen {
            release_one(renderer, off);
        }
    }
}

fn release_one(renderer: &mut Renderer, off: &Offscreen) {
    renderer.override_image(&off.image, None);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kernel_radius_is_three_sigma() {
        assert_eq!(radius(0.05), 0);
        assert_eq!(radius(2.0), 6);
        assert_eq!(radius(13.4), 41);
    }
}
