//! Exécution des rendus hors écran d'une image : rendu Vello de la zone, puis flou gaussien
//! séparable en compute (`blur.wgsl`, `blur_v.wgsl`) pour un calque flouté, ou dégradé exact en
//! perspective sur la couverture rendue (`paint.wgsl`) ; la texture obtenue remplace l'image
//! que la scène principale dessine (`Renderer::override_image`).

use crate::gpu::GpuError;
use crate::scene::{Frame, Offscreen, PaintJob, Pass};
use vello::peniko::Color as PenikoColor;
use vello::{AaConfig, RenderParams, Renderer, wgpu};

/// Taille des paramètres de `pass.wgsl` : en-tête, trois `vec4`, puis la table de couleur.
const PASS_PARAMS: usize = 64 + crate::color_fx::LUT_N * 16;
/// Textures d'un rendu hors écran, réutilisées d'une image à l'autre.
struct Slot {
    width: u32,
    height: u32,
    /// Sortie de Vello (RGBA8 non prémultiplié).
    target: wgpu::TextureView,
    /// Second rendu Vello (calque d'une fusion, l'arrière-plan allant dans `target`).
    second: wgpu::TextureView,
    /// Après la passe horizontale (RGBA16F prémultiplié).
    mid: wgpu::TextureView,
    /// Résultat (RGBA8 non prémultiplié), copié par Vello dans son atlas d'images.
    out: wgpu::Texture,
    out_view: wgpu::TextureView,
}

pub(crate) struct Blur {
    horizontal: wgpu::ComputePipeline,
    vertical: wgpu::ComputePipeline,
    paint: wgpu::ComputePipeline,
    luma: wgpu::ComputePipeline,
    blend: wgpu::ComputePipeline,
    effects: wgpu::ComputePipeline,
    slots: Vec<Slot>,
}

/// Paramètres de `paint.wgsl` (disposition de `Params`, arrêts à la suite).
fn paint_params(job: &PaintJob) -> Vec<u8> {
    let mut b = Vec::with_capacity(80 + 32 * job.stops.len());
    let mut f = |v: f32| b.extend_from_slice(&v.to_le_bytes());
    for row in &job.matrix {
        f(row[0]);
        f(row[1]);
        f(row[2]);
        f(0.0);
    }
    let mut out = b;
    for u in [job.kind, job.extend, job.stops.len() as u32, 0] {
        out.extend_from_slice(&u.to_le_bytes());
    }
    for v in job.a {
        out.extend_from_slice(&v.to_le_bytes());
    }
    for (offset, color) in &job.stops {
        for v in [*offset, 0.0, 0.0, 0.0] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        for v in color {
            out.extend_from_slice(&v.to_le_bytes());
        }
    }
    if job.stops.is_empty() {
        out.extend_from_slice(&[0u8; 32]);
    }
    out
}

pub(crate) fn pipeline(device: &wgpu::Device, source: &str, entry: &str) -> wgpu::ComputePipeline {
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

pub(crate) fn texture(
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
            paint: pipeline(device, include_str!("paint.wgsl"), "paint"),
            luma: pipeline(device, include_str!("luma.wgsl"), "luma"),
            blend: pipeline(device, include_str!("blend.wgsl"), "blend"),
            effects: pipeline(device, include_str!("pass.wgsl"), "apply"),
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
                second: view(texture(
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

    /// Paramètres de `pass.wgsl` (disposition de `Params`).
    fn pass_params(device: &wgpu::Device, queue: &wgpu::Queue, pass: &Pass) -> wgpu::Buffer {
        let mut b = [0u8; PASS_PARAMS];
        let mut put = |at: usize, v: [u8; 4]| b[at..at + 4].copy_from_slice(&v);
        let (kind, octaves, seed, a, bb, c): (u32, u32, u32, [f32; 4], [f32; 4], [f32; 4]) =
            match *pass {
                Pass::Copy => (0, 0, 0, [0.0; 4], [0.0; 4], [0.0; 4]),
                Pass::Tint {
                    black,
                    white,
                    amount,
                } => (
                    1,
                    0,
                    0,
                    [black[0], black[1], black[2], 0.0],
                    [white[0], white[1], white[2], 0.0],
                    [amount, 0.0, 0.0, 0.0],
                ),
                Pass::Threshold(t) => (2, 0, 0, [t, 0.0, 0.0, 0.0], [0.0; 4], [0.0; 4]),
                Pass::Lut(_) => (5, 0, 0, [0.0; 4], [0.0; 4], [0.0; 4]),
                Pass::RgbSplit { dir, radial } => (
                    7,
                    0,
                    0,
                    [dir[0], dir[1], if radial { 1.0 } else { 0.0 }, 0.0],
                    [0.0; 4],
                    [0.0; 4],
                ),
                Pass::HueSaturation {
                    hue,
                    saturation,
                    lightness,
                } => (
                    6,
                    0,
                    0,
                    [hue, saturation, lightness, 0.0],
                    [0.0; 4],
                    [0.0; 4],
                ),
                Pass::Directional { dir, sigma } => {
                    (3, 0, 0, [dir[0], dir[1], sigma, 0.0], [0.0; 4], [0.0; 4])
                }
                Pass::Displace {
                    amount,
                    size,
                    origin,
                    offset,
                    evolution,
                    octaves,
                    seed,
                } => (
                    4,
                    octaves,
                    seed,
                    [amount, size, origin[0], origin[1]],
                    [offset[0], offset[1], evolution, 0.0],
                    [0.0; 4],
                ),
            };
        put(0, kind.to_le_bytes());
        put(4, octaves.to_le_bytes());
        put(8, seed.to_le_bytes());
        for (k, v) in a.iter().chain(&bb).chain(&c).enumerate() {
            put(16 + 4 * k, v.to_le_bytes());
        }
        if let Pass::Lut(lut) = pass {
            for (k, v) in lut.iter().flatten().enumerate() {
                put(64 + 4 * k, v.to_le_bytes());
            }
        }
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("kinetik-pass-params"),
            size: PASS_PARAMS as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(&buffer, 0, &b);
        buffer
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
            let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("kinetik-offscreen"),
            });
            if let Some(job) = &off.blend {
                // Le calque est déjà dans `target` ; l'arrière-plan va dans `second`.
                renderer
                    .render_to_texture(
                        device,
                        queue,
                        &job.backdrop,
                        &slot.second,
                        &RenderParams {
                            base_color: PenikoColor::TRANSPARENT,
                            width: size.0,
                            height: size.1,
                            antialiasing_method: AaConfig::Area,
                        },
                    )
                    .map_err(|e| GpuError::Vello(e.to_string()))?;
                let uniform = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("kinetik-blend-params"),
                    size: 16,
                    usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                let mut b = [0u8; 16];
                b[0..4].copy_from_slice(&job.mode.to_le_bytes());
                b[4..8].copy_from_slice(&job.seed.to_le_bytes());
                queue.write_buffer(&uniform, 0, &b);
                let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("kinetik-blend"),
                    layout: &self.blend.get_bind_group_layout(0),
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: wgpu::BindingResource::TextureView(&slot.second),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: wgpu::BindingResource::TextureView(&slot.target),
                        },
                        wgpu::BindGroupEntry {
                            binding: 2,
                            resource: wgpu::BindingResource::TextureView(&slot.out_view),
                        },
                        wgpu::BindGroupEntry {
                            binding: 3,
                            resource: uniform.as_entire_binding(),
                        },
                    ],
                });
                {
                    let mut pass =
                        encoder.begin_compute_pass(&wgpu::ComputePassDescriptor::default());
                    pass.set_pipeline(&self.blend);
                    pass.set_bind_group(0, &group, &[]);
                    pass.dispatch_workgroups(size.0.div_ceil(16), size.1.div_ceil(16), 1);
                }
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
                continue;
            }
            let pass = if let Some(inverted) = off.luma {
                let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("kinetik-luma-params"),
                    size: 16,
                    usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                let mut b = [0u8; 16];
                b[0..4].copy_from_slice(&u32::from(inverted).to_le_bytes());
                queue.write_buffer(&buffer, 0, &b);
                Some((&self.luma, buffer))
            } else if let Some(job) = &off.paint {
                let bytes = paint_params(job);
                let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("kinetik-paint-params"),
                    size: bytes.len() as u64,
                    usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                queue.write_buffer(&buffer, 0, &bytes);
                Some((&self.paint, buffer))
            } else {
                None
            };
            if let Some((pipeline, buffer)) = pass {
                self.pass(
                    device,
                    &mut encoder,
                    pipeline,
                    (&slot.target, &slot.out_view),
                    &buffer,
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
                continue;
            }
            // Passes d'effets dans l'ordre (alternance de deux textures), puis flou gaussien ou
            // copie vers la sortie.
            let (mut src, mut dst) = (&slot.target, &slot.second);
            for p in &off.passes {
                let params = Self::pass_params(device, queue, p);
                self.pass(
                    device,
                    &mut encoder,
                    &self.effects,
                    (src, dst),
                    &params,
                    size,
                );
                std::mem::swap(&mut src, &mut dst);
            }
            if off.sigma.0 > 0.1 || off.sigma.1 > 0.1 {
                let (px, py) = (
                    Self::params(device, queue, off.sigma.0),
                    Self::params(device, queue, off.sigma.1),
                );
                self.pass(
                    device,
                    &mut encoder,
                    &self.horizontal,
                    (src, &slot.mid),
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
            } else {
                let copy = Self::pass_params(device, queue, &Pass::Copy);
                self.pass(
                    device,
                    &mut encoder,
                    &self.effects,
                    (src, &slot.out_view),
                    &copy,
                    size,
                );
            }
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

    #[test]
    fn paint_params_follow_the_wgsl_layout() {
        let job = PaintJob {
            matrix: [[1.0, 2.0, 3.0], [4.0, 5.0, 6.0], [7.0, 8.0, 9.0]],
            kind: 1,
            extend: 2,
            a: [10.0, 11.0, 12.0, 13.0],
            stops: vec![(0.25, [0.1, 0.2, 0.3, 0.4])],
        };
        let b = paint_params(&job);
        let f = |i: usize| f32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
        let u = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
        assert_eq!(b.len(), 80 + 32);
        assert_eq!((f(0), f(16), f(40)), (1.0, 4.0, 9.0));
        assert_eq!((u(48), u(52), u(56)), (1, 2, 1));
        assert_eq!((f(64), f(76)), (10.0, 13.0));
        assert_eq!((f(80), f(96), f(108)), (0.25, 0.1, 0.4));
    }
}
