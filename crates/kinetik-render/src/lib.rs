//! Rendu : construction de la scène Vello, 2,5D, effets, motion blur.
//!
//! Le rendu est une fonction pure `render(project, comp, t) -> Image` : [`build_scene`] ne dépend
//! que du projet et du temps, [`Renderer`] ne fait que l'exécuter sur le GPU.

pub mod gpu;
pub mod image;
pub mod scene;

pub use gpu::{GpuError, GpuRenderer};
pub use image::{Image, max_abs_diff, ssim};
pub use scene::{build_scene, to_peniko};

use kinetik_core::Project;
use std::fmt;

/// Erreur de rendu.
#[derive(Debug)]
pub enum RenderError {
    UnknownComp(String),
    Gpu(GpuError),
}

impl fmt::Display for RenderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RenderError::UnknownComp(id) => write!(f, "composition introuvable : « {id} »"),
            RenderError::Gpu(e) => e.fmt(f),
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
}

impl Renderer {
    pub fn new() -> Result<Self, RenderError> {
        Ok(Self {
            gpu: GpuRenderer::new()?,
        })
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
        let scene = build_scene(project, comp, t);
        Ok(self.gpu.render(&scene, comp.size.0, comp.size.1)?)
    }
}
