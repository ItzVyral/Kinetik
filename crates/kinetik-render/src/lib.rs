//! Rendu : construction de la scène Vello, 2,5D, effets, motion blur.
//!
//! Le rendu est une fonction pure `render(project, comp, t) -> Image` : [`build_scene`] ne dépend
//! que du projet et du temps, [`Renderer`] ne fait que l'exécuter sur le GPU.

pub mod cache;
mod canvas;
pub mod color_fx;
mod expr;
pub mod footage;
pub mod gpu;
pub mod image;
pub mod interp;
mod offscreen;
pub mod parallel;
pub mod particles;
mod project;
pub mod scene;
mod text;
pub mod turbulence;

pub use gpu::{GpuError, GpuRenderer};
pub use image::{Image, Resolution, max_abs_diff, ssim};
pub use scene::{
    Frame, Offscreen, PaintJob, Pass, build_scene, build_scene_at, build_scene_scaled,
    layer_bounds, scaled_size, shutter_offsets, to_peniko,
};
pub use vello::kurbo;
/// wgpu tel que l'utilise Vello (même version que celle d'eframe/egui-wgpu).
pub use vello::wgpu;

use kinetik_core::{Composition, Project};
use kinetik_text::{FontDb, FontError};
use std::collections::HashMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;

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
    /// Moteur d'expressions (absent s'il n'a pas pu démarrer : erreur dans `expression_errors`).
    expressions: Option<kinetik_expr::Engine>,
    expression_errors: Vec<String>,
    /// Dossier du projet (chemins relatifs des médias : musique pour `audio.amp()`).
    project_dir: Option<PathBuf>,
    audio: HashMap<PathBuf, Option<Arc<kinetik_expr::AudioEnvelopes>>>,
    /// Images des calques métrage, partagées avec les jumeaux ([`Self::fork`]).
    footage: footage::FootageStore,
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
            expressions: None,
            expression_errors: Vec::new(),
            project_dir: None,
            audio: HashMap::new(),
            footage: footage::FootageStore::new(),
        }
        .with_expressions())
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
            expressions: None,
            expression_errors: Vec::new(),
            project_dir: None,
            audio: HashMap::new(),
            footage: footage::FootageStore::new(),
        }
        .with_expressions())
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
        self.render_to_view_scaled(project, comp_id, t, 1.0, view)
    }

    /// Comme [`Self::render_to_view`], à la résolution `scale` : la texture fait
    /// [`scaled_size`]`(comp.size, scale)`.
    pub fn render_to_view_scaled(
        &mut self,
        project: &Project,
        comp_id: &str,
        t: f64,
        scale: f64,
        view: &wgpu::TextureView,
    ) -> Result<(), RenderError> {
        let comp = project
            .comp(comp_id)
            .ok_or_else(|| RenderError::UnknownComp(comp_id.to_owned()))?;
        let frames = self.frames(project, comp, t, scale);
        let (w, h) = scaled_size(comp.size, scale);
        Ok(self.gpu.render_frames_to_view(&frames, view, w, h)?)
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

    /// Moteur jumeau pour un autre fil : même GPU, mêmes polices et dossier de projet, son
    /// propre moteur d'expressions. Le rendu étant une fonction pure du projet et du temps, les
    /// deux produisent les mêmes images.
    pub fn fork(&self) -> Result<Self, RenderError> {
        Ok(Self {
            gpu: self.gpu.fork()?,
            fonts: self.fonts.fork(),
            missing: Vec::new(),
            expressions: None,
            expression_errors: Vec::new(),
            project_dir: self.project_dir.clone(),
            audio: self.audio.clone(),
            footage: self.footage.clone(),
        }
        .with_expressions())
    }

    /// Reprend les diagnostics (glyphes manquants, erreurs d'expressions) d'un jumeau.
    pub fn absorb(&mut self, other: &Renderer) {
        for c in &other.missing {
            if !self.missing.contains(c) {
                self.missing.push(*c);
            }
        }
        for e in &other.expression_errors {
            if !self.expression_errors.contains(e) {
                self.expression_errors.push(e.clone());
            }
        }
    }

    fn with_expressions(mut self) -> Self {
        match kinetik_expr::Engine::new() {
            Ok(e) => self.expressions = Some(e),
            Err(e) => self
                .expression_errors
                .push(format!("moteur d'expressions : {e}")),
        }
        self
    }

    /// Dossier du projet, pour retrouver la musique des expressions `audio.amp()`.
    pub fn set_project_dir(&mut self, dir: impl Into<PathBuf>) {
        self.project_dir = Some(dir.into());
    }

    /// Erreurs de métrage (média introuvable, ffmpeg absent…) rencontrées depuis la création.
    pub fn footage_errors(&self) -> Vec<String> {
        self.footage.errors()
    }

    /// Caractéristiques (taille, cadence, nombre d'images) du métrage de l'asset `asset`.
    pub fn footage_info(&self, project: &Project, asset: &str) -> Option<footage::MediaInfo> {
        let src = footage::ProjectFootage {
            project,
            dir: self.project_dir.as_deref(),
            store: &self.footage,
        };
        self.footage.info(&src.path(asset)?)
    }

    /// Erreurs d'expressions rencontrées depuis la création (sans doublon).
    pub fn expression_errors(&self) -> &[String] {
        &self.expression_errors
    }

    /// Enveloppes audio de la musique de `comp` (décodée et analysée une fois).
    fn audio_for(
        &mut self,
        project: &Project,
        comp: &Composition,
    ) -> Option<Arc<kinetik_expr::AudioEnvelopes>> {
        let a = comp.audio.as_ref()?;
        let asset = project.assets.get(&a.asset)?;
        let path = Path::new(&asset.path);
        let path = match &self.project_dir {
            Some(d) if path.is_relative() => d.join(path),
            _ => path.to_owned(),
        };
        if let Some(e) = self.audio.get(&path) {
            return e.clone();
        }
        let env = match kinetik_audio::decode_file(&path) {
            Ok(clip) => {
                let b = kinetik_audio::BandAnalysis::new(&clip.mono(), clip.sample_rate);
                Some(Arc::new(kinetik_expr::AudioEnvelopes::new(
                    kinetik_audio::HOP,
                    a.start_in_file,
                    &b.low,
                    &b.mid,
                    &b.wide,
                )))
            }
            Err(e) => {
                self.expression_errors
                    .push(format!("audio des expressions : {} : {e}", path.display()));
                None
            }
        };
        self.audio.insert(path, env.clone());
        env
    }

    /// Scènes à rendre pour l'image `t` : une, ou les sous-images de motion blur.
    fn frames(&mut self, project: &Project, comp: &Composition, t: f64, scale: f64) -> Vec<Frame> {
        let offsets = shutter_offsets(project, comp, t);
        let codes: Vec<&String> = project
            .comps
            .values()
            .flat_map(|c| c.layers.iter())
            .flat_map(|l| l.expressions.values())
            .collect();
        let (dir, store) = (self.project_dir.clone(), self.footage.clone());
        let src = footage::ProjectFootage {
            project,
            dir: dir.as_deref(),
            store: &store,
        };
        let footage = Some(&src as &dyn footage::FootageSource);
        if codes.is_empty() || self.expressions.is_none() {
            let (fonts, missing) = (&mut self.fonts, &mut self.missing);
            return offsets
                .into_iter()
                .map(|d| {
                    scene::build_scene_with(
                        project, comp, t, d, scale, fonts, missing, None, footage,
                    )
                })
                .collect();
        }
        let audio = if codes.iter().any(|c| c.contains("audio")) {
            self.audio_for(project, comp)
        } else {
            None
        };
        let Some(engine) = self.expressions.as_ref() else {
            return Vec::new();
        };
        let hook = expr::ExprHook::new(engine, audio);
        let (fonts, missing) = (&mut self.fonts, &mut self.missing);
        let frames = offsets
            .into_iter()
            .map(|d| {
                scene::build_scene_with(
                    project,
                    comp,
                    t,
                    d,
                    scale,
                    fonts,
                    missing,
                    Some(&hook),
                    footage,
                )
            })
            .collect();
        for e in hook.errors.into_inner() {
            if !self.expression_errors.contains(&e) {
                self.expression_errors.push(e);
            }
        }
        frames
    }

    /// Donne à `f` les polices du renderer et l'accroche des expressions de `comp` (exports
    /// vectoriels comme Lottie, qui évaluent les transforms sans rendre d'image).
    pub fn with_expression_hook<R>(
        &mut self,
        project: &Project,
        comp: &Composition,
        f: impl FnOnce(&mut FontDb, Option<&dyn kinetik_anim::TransformHook>) -> R,
    ) -> R {
        let any = project
            .comps
            .values()
            .flat_map(|c| c.layers.iter())
            .flat_map(|l| l.expressions.values())
            .any(|c| c.contains("audio"));
        let audio = if any {
            self.audio_for(project, comp)
        } else {
            None
        };
        let Some(engine) = self.expressions.as_ref() else {
            return f(&mut self.fonts, None);
        };
        let hook = expr::ExprHook::new(engine, audio);
        let r = f(&mut self.fonts, Some(&hook));
        for e in hook.errors.into_inner() {
            if !self.expression_errors.contains(&e) {
                self.expression_errors.push(e);
            }
        }
        r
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
        self.render_scaled(project, comp_id, t, 1.0)
    }

    /// Image de la composition à la résolution `scale` (1 : pleine, 0,5 : moitié…).
    pub fn render_scaled(
        &mut self,
        project: &Project,
        comp_id: &str,
        t: f64,
        scale: f64,
    ) -> Result<Image, RenderError> {
        let comp = project
            .comp(comp_id)
            .ok_or_else(|| RenderError::UnknownComp(comp_id.to_owned()))?;
        let frames = self.frames(project, comp, t, scale);
        let (w, h) = scaled_size(comp.size, scale);
        Ok(self.gpu.render_frames(&frames, w, h)?)
    }
}
