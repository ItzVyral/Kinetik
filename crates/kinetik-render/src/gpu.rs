//! Contexte GPU headless : wgpu (Vulkan sur Linux) + Vello, rendu vers une texture RGBA8 puis
//! relecture CPU.
//!
//! Anti-aliasing **analytique** (`AaConfig::Area`, couverture exacte, cf.
//! `docs/after-effects/06-motion-blur-rendu.md` §2).

use crate::Image;
use crate::offscreen::Blur;
use crate::scene::Frame;
use std::fmt;
use vello::peniko::Color as PenikoColor;
use vello::{AaConfig, AaSupport, RenderParams, Renderer, RendererOptions, wgpu};

/// Erreur d'initialisation ou de rendu GPU.
#[derive(Debug)]
pub enum GpuError {
    /// Aucun adaptateur wgpu (pilote Vulkan absent ?).
    NoAdapter(String),
    Device(String),
    Vello(String),
    Readback(String),
}

impl fmt::Display for GpuError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GpuError::NoAdapter(e) => write!(
                f,
                "aucun GPU utilisable ({e}) ; sur Arch, installer vulkan-icd-loader et le pilote \
                 (vulkan-radeon, vulkan-intel ou nvidia-utils)"
            ),
            GpuError::Device(e) => write!(f, "ouverture du périphérique GPU impossible : {e}"),
            GpuError::Vello(e) => write!(f, "erreur de rendu Vello : {e}"),
            GpuError::Readback(e) => write!(f, "relecture de l'image GPU impossible : {e}"),
        }
    }
}

impl std::error::Error for GpuError {}

struct Target {
    width: u32,
    height: u32,
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    buffer: wgpu::Buffer,
    bytes_per_row: u32,
}

/// Moteur de rendu GPU réutilisable (la compilation des shaders est faite une seule fois).
pub struct GpuRenderer {
    device: wgpu::Device,
    queue: wgpu::Queue,
    renderer: Renderer,
    blur: Blur,
    target: Option<Target>,
    adapter_name: String,
}

impl fmt::Debug for GpuRenderer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GpuRenderer")
            .field("adapter", &self.adapter_name)
            .finish_non_exhaustive()
    }
}

impl GpuRenderer {
    /// Ouvre le GPU le plus performant disponible.
    pub fn new() -> Result<Self, GpuError> {
        pollster::block_on(Self::new_async())
    }

    async fn new_async() -> Result<Self, GpuError> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                ..Default::default()
            })
            .await
            .map_err(|e| GpuError::NoAdapter(e.to_string()))?;
        let adapter_name = adapter.get_info().name;
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor::default())
            .await
            .map_err(|e| GpuError::Device(e.to_string()))?;
        Self::from_device(device, queue, adapter_name)
    }

    /// Moteur sur un périphérique existant (celui de l'application, pour partager les textures).
    pub fn from_device(
        device: wgpu::Device,
        queue: wgpu::Queue,
        adapter_name: String,
    ) -> Result<Self, GpuError> {
        let renderer = Renderer::new(
            &device,
            RendererOptions {
                use_cpu: false,
                antialiasing_support: AaSupport::area_only(),
                num_init_threads: None,
                pipeline_cache: None,
            },
        )
        .map_err(|e| GpuError::Vello(e.to_string()))?;
        let blur = Blur::new(&device);
        Ok(Self {
            device,
            queue,
            renderer,
            blur,
            target: None,
            adapter_name,
        })
    }

    /// Nom de l'adaptateur GPU utilisé.
    pub fn adapter_name(&self) -> &str {
        &self.adapter_name
    }

    fn target(&mut self, width: u32, height: u32) -> &Target {
        let fits = self
            .target
            .as_ref()
            .is_some_and(|t| t.width == width && t.height == height);
        if !fits {
            let size = wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            };
            let texture = self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("kinetik-target"),
                size,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            });
            let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
            let bytes_per_row = (width * 4).div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
                * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
            let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("kinetik-readback"),
                size: u64::from(bytes_per_row) * u64::from(height),
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            self.target = Some(Target {
                width,
                height,
                texture,
                view,
                buffer,
                bytes_per_row,
            });
        }
        // Créée ci-dessus si absente.
        match &self.target {
            Some(t) => t,
            None => unreachable!("cible créée juste au-dessus"),
        }
    }

    /// Rend une scène dans une texture de l'appelant (`Rgba8Unorm`, usage `STORAGE_BINDING`),
    /// sans relecture : pour l'affichage temps réel.
    /// Rend `frame` (rendus hors écran puis scène principale) dans `view`.
    pub fn render_to_view(
        &mut self,
        frame: &Frame,
        view: &wgpu::TextureView,
        width: u32,
        height: u32,
    ) -> Result<(), GpuError> {
        let params = RenderParams {
            base_color: PenikoColor::TRANSPARENT,
            width: width.max(1),
            height: height.max(1),
            antialiasing_method: AaConfig::Area,
        };
        self.blur
            .run(&self.device, &self.queue, &mut self.renderer, frame)?;
        let r = self
            .renderer
            .render_to_texture(&self.device, &self.queue, &frame.scene, view, &params)
            .map_err(|e| GpuError::Vello(e.to_string()));
        Blur::release(&mut self.renderer, frame);
        r
    }

    /// Rend une scène sur fond transparent et relit l'image (sRGB, alpha droit).
    pub fn render(&mut self, frame: &Frame, width: u32, height: u32) -> Result<Image, GpuError> {
        let (width, height) = (width.max(1), height.max(1));
        self.target(width, height);
        let Some(target) = &self.target else {
            return Err(GpuError::Readback("cible absente".into()));
        };
        let params = RenderParams {
            base_color: PenikoColor::TRANSPARENT,
            width,
            height,
            antialiasing_method: AaConfig::Area,
        };
        self.blur
            .run(&self.device, &self.queue, &mut self.renderer, frame)?;
        let r = self
            .renderer
            .render_to_texture(
                &self.device,
                &self.queue,
                &frame.scene,
                &target.view,
                &params,
            )
            .map_err(|e| GpuError::Vello(e.to_string()));
        Blur::release(&mut self.renderer, frame);
        r?;

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        encoder.copy_texture_to_buffer(
            target.texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &target.buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(target.bytes_per_row),
                    rows_per_image: None,
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit([encoder.finish()]);

        let slice = target.buffer.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|e| GpuError::Readback(e.to_string()))?;
        rx.recv()
            .map_err(|e| GpuError::Readback(e.to_string()))?
            .map_err(|e| GpuError::Readback(e.to_string()))?;

        let mut img = Image::new(width, height);
        {
            let data = slice
                .get_mapped_range()
                .map_err(|e| GpuError::Readback(e.to_string()))?;
            let row = width as usize * 4;
            for y in 0..height as usize {
                let src = y * target.bytes_per_row as usize;
                img.pixels[y * row..(y + 1) * row].copy_from_slice(&data[src..src + row]);
            }
        }
        target.buffer.unmap();
        // Vello écrit la cible en alpha droit (non prémultiplié) : rien à convertir (vérifié par
        // le test `renders_and_reads_back_pixels`).
        Ok(img)
    }
}
