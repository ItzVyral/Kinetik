//! Rendu : construction de la scène Vello, 2,5D, effets, motion blur.
//!
//! Le rendu est une fonction pure `render(project, comp, t) -> Image` : [`build_scene`] ne dépend
//! que du projet et du temps, [`Renderer`] ne fait que l'exécuter sur le GPU.

mod canvas;
pub mod gpu;
pub mod image;
mod offscreen;
mod project;
pub mod scene;
mod text;
pub mod turbulence;

pub use gpu::{GpuError, GpuRenderer};
pub use image::{Image, max_abs_diff, ssim};
pub use scene::{
    Frame, Offscreen, PaintJob, Pass, build_scene, build_scene_at, layer_bounds, shutter_offsets,
    to_peniko,
};
pub use vello::kurbo;
/// wgpu tel que l'utilise Vello (même version que celle d'eframe/egui-wgpu).
pub use vello::wgpu;

use kinetik_core::Project;
use kinetik_text::{FontDb, FontError};
use std::fmt;

/// Erreur de rendu.
#[derive(Debug)]
pub enum RenderError {
    UnknownComp(String),
    Gpu(GpuError),
    Fonts(FontError),
}

impl fmt::Display for RenderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RenderError::UnknownComp(id) => write!(f, "composition introuvable : « {id} »"),
            RenderError::Gpu(e) => e.fmt(f),
            RenderError::Fonts(e) => write!(f, "polices : {e}"),
        }
    }
}

impl std::error::Error for RenderError {}

impl From<GpuError> for RenderError {
    fn from(e: GpuError) -> Self {
        RenderError::Gpu(e)
    }
}

/// Moteur de rendu de compositions (GPU).
#[derive(Debug)]
pub struct Renderer {
    gpu: GpuRenderer,
    fonts: FontDb,
    missing: Vec<char>,
}

impl Renderer {
    /// Polices livrées + polices système en repli (`KINETIK_SYSTEM_FONTS=0` : livrées seules).
    pub fn new() -> Result<Self, RenderError> {
        let system = std::env::var("KINETIK_SYSTEM_FONTS").map_or(true, |v| v != "0");
        Self::with_system_fonts(system)
    }

    /// `system = false` : polices livrées uniquement, rendu identique sur toutes les machines
    /// (golden tests).
    pub fn with_system_fonts(system: bool) -> Result<Self, RenderError> {
        let fonts = if system {
            FontDb::new()
        } else {
            FontDb::bundled_only()
        };
        Ok(Self {
            gpu: GpuRenderer::new()?,
            fonts: fonts.map_err(RenderError::Fonts)?,
            missing: Vec::new(),
        })
    }

    /// Moteur sur le périphérique GPU de l'application (textures partagées avec l'interface).
    pub fn from_device(
        device: wgpu::Device,
        queue: wgpu::Queue,
        adapter_name: String,
        system_fonts: bool,
    ) -> Result<Self, RenderError> {
        let fonts = if system_fonts {
            FontDb::new()
        } else {
            FontDb::bundled_only()
        };
        Ok(Self {
            gpu: GpuRenderer::from_device(device, queue, adapter_name)?,
            fonts: fonts.map_err(RenderError::Fonts)?,
            missing: Vec::new(),
        })
    }

    /// Rend la composition à l'instant `t` dans une texture `Rgba8Unorm` (sRGB, alpha droit) de
    /// la taille de la composition, sans relecture.
    pub fn render_to_view(
        &mut self,
        project: &Project,
        comp_id: &str,
        t: f64,
        view: &wgpu::TextureView,
    ) -> Result<(), RenderError> {
        let comp = project
            .comp(comp_id)
            .ok_or_else(|| RenderError::UnknownComp(comp_id.to_owned()))?;
        let frames = self.frames(project, comp, t);
        Ok(self
            .gpu
            .render_frames_to_view(&frames, view, comp.size.0, comp.size.1)?)
    }

    /// Boîtes englobantes des calques de `comp_id` à `t`, dans le repère de chaque calque
    /// (cf. [`layer_bounds`]).
    pub fn layer_bounds(
        &mut self,
        project: &Project,
        comp_id: &str,
        t: f64,
    ) -> Vec<Option<kurbo::Rect>> {
        let Some(comp) = project.comp(comp_id) else {
            return Vec::new();
        };
        comp.layers
            .iter()
            .map(|l| layer_bounds(project, comp, l, t, &mut self.fonts))
            .collect()
    }

    /// Scènes à rendre pour l'image `t` : une, ou les sous-images de motion blur.
    fn frames(
        &mut self,
        project: &Project,
        comp: &kinetik_core::Composition,
        t: f64,
    ) -> Vec<Frame> {
        shutter_offsets(project, comp, t)
            .into_iter()
            .map(|d| build_scene_at(project, comp, t, d, &mut self.fonts, &mut self.missing))
            .collect()
    }

    /// Caractères sans glyphe dans aucune police (« tofu ») rencontrés depuis la création.
    pub fn missing_glyphs(&self) -> &[char] {
        &self.missing
    }

    /// Nom du GPU utilisé.
    pub fn adapter_name(&self) -> &str {
        self.gpu.adapter_name()
    }

    /// Image de la composition `comp_id` à l'instant `t` (s).
    pub fn render(
        &mut self,
        project: &Project,
        comp_id: &str,
        t: f64,
    ) -> Result<Image, RenderError> {
        let comp = project
            .comp(comp_id)
            .ok_or_else(|| RenderError::UnknownComp(comp_id.to_owned()))?;
        let frames = self.frames(project, comp, t);
        Ok(self.gpu.render_frames(&frames, comp.size.0, comp.size.1)?)
    }
}
