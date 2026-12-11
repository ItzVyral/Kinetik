//! Application egui : état partagé, boucle principale (lecture, raccourcis, menus) et panneaux
//! ancrables (`08-interface-et-raccourcis.md` §1).

mod actions;
mod assistant;
mod audio;
mod context;
mod cutting;
pub mod export;
mod frames;
mod graph;
mod hits;
mod learn;
mod library;
mod ops;
mod panels;
mod segment;
mod theme;
mod thumbs;
mod timeline;
mod viewer;
mod workspace;

pub use actions::Action;

use crate::doc::{Autosave, Document};
use crate::edit;
use crate::props::{self, KeyClip, PropId, TransformField};
use eframe::egui;
use egui_dock::{DockArea, DockState, TabViewer};
use kinetik_core::{Color, LayerId, LayerKind, Marker, Project};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::time::Instant;

/// Panneaux ancrables.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Tab {
    Project,
    Viewer,
    Timeline,
    Properties,
    Presets,
    History,
    Preview,
    Info,
    Learn,
    Library,
    Cutting,
}

impl Tab {
    fn title(self) -> &'static str {
        match self {
            Tab::Project => "Projet",
            Tab::Viewer => "Composition",
            Tab::Timeline => "Timeline",
            Tab::Properties => "Propriétés",
            Tab::Presets => "Effets & presets",
            Tab::History => "Historique",
            Tab::Preview => "Aperçu",
            Tab::Info => "Info",
            Tab::Learn => "Apprendre",
            Tab::Library => "Bibliothèque",
            Tab::Cutting => "Montage",
        }
    }
}

/// Outil actif du viewer (AE : V, W, Y, H, G, Ctrl+T, Q).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Select,
    Rotate,
    Anchor,
    Hand,
    Pen,
    Text,
    Rect,
    Ellipse,
    Roto,
}

/// Keyframe copiée : propriété, décalage depuis la première copiée, contenu.
#[derive(Debug, Clone)]
struct CopiedKey {
    prop: PropId,
    dt: f64,
    clip: KeyClip,
}

/// État de l'application, partagé par les panneaux.
pub struct State {
    pub doc: Document,
    /// Temps courant (temps de comp, s).
    pub time: f64,
    pub playing: bool,
    play_anchor: Option<(Instant, f64)>,
    /// Zone de travail (B / N).
    pub work_area: Option<(f64, f64)>,
    pub tool: Tool,
    pub snapping: bool,
    pub safe_zones: bool,
    pub gpu: Option<frames::Gpu>,
    renderer: Option<kinetik_render::Renderer>,
    frames: frames::FrameCache,
    /// Fils de pré-rendu (créés à la première lecture).
    prefetch: Option<frames::Prefetch>,
    /// Instantané partagé du projet pour les fils de pré-rendu, par révision.
    snapshot: Option<(u64, std::sync::Arc<Project>)>,
    /// Empreinte du projet (cache disque) et sa révision.
    snapshot_hash: Option<(u64, u64)>,
    /// Résolution du viewer (`None` : automatique selon le zoom, comme AE).
    pub resolution: Option<kinetik_render::Resolution>,
    /// Pixels d'écran par pixel de comp (zoom du viewer × densité de l'écran).
    pub view_zoom: f32,
    /// Boîtes des calques (repère calque) pour le viewer, avec leur clé (révision, image).
    bounds: (Option<(u64, i64)>, Vec<Option<kinetik_render::kurbo::Rect>>),
    pub music: Option<audio::Music>,
    pub viewer: viewer::ViewerState,
    pub timeline: timeline::TimelineState,
    pub graph: graph::GraphState,
    clipboard: Vec<CopiedKey>,
    palette: Option<(String, usize)>,
    pub comp_settings: bool,
    /// Assistant paroles → animation (ouvert si présent).
    pub assistant: Option<assistant::Form>,
    /// « Mots sur le tempo » (ouvert si présent).
    pub words: Option<learn::WordsForm>,
    /// Calque en cours de renommage (Entrée) et nom saisi.
    pub rename: Option<(usize, String)>,
    /// Vignettes et formes d'onde des clips.
    pub thumbs: thumbs::Thumbs,
    /// Bibliothèque de clips.
    pub library: library::LibraryState,
    /// Mode montage.
    pub cutting: cutting::CutState,
    /// Fenêtre « Edit anime » ouverte, avec le style choisi.
    pub anime_edit: Option<crate::anime_edit::Style>,
    /// Détourage (ou téléchargement du modèle) en cours.
    pub segment: Option<segment::Job>,
    /// Fenêtre « modèle de détourage absent ».
    pub segment_prompt: bool,
    /// Alt enfoncé au début d'un coup de Roto Brush (arrière-plan).
    pub roto_alt: bool,
    /// Analyse des frappes en cours.
    pub hits_job: Option<hits::Job>,
    /// Espace de travail demandé (appliqué par l'application, qui possède la disposition).
    workspace: Option<workspace::Workspace>,
    status: Option<(String, Instant)>,
    /// File d'attente de rendu (Ctrl+M).
    pub queue: export::RenderQueue,
    autosave: Autosave,
    /// Dernière touche simple et son instant (doubles frappes UU, LL).
    last_key: Option<(egui::Key, Instant)>,
    /// Aperçu de preset au survol.
    pub preview: Option<Preview>,
    preview_counter: u64,
    /// Champ texte à focaliser (nouveau calque texte).
    pub focus_text: bool,
    pending: Vec<Action>,
    /// Cadence mesurée pendant la lecture.
    pub perf: Perf,
}

/// Cadence de lecture : intervalle entre images et temps de rendu (moyennes glissantes).
#[derive(Debug, Default, Clone, Copy)]
pub struct Perf {
    last: Option<Instant>,
    /// Intervalle moyen entre deux images affichées (s).
    pub frame_dt: f64,
    /// Temps moyen d'un rendu Vello hors cache (s), soumission comprise.
    pub render: f64,
}

impl Perf {
    const SMOOTH: f64 = 0.05;

    fn mix(avg: &mut f64, v: f64) {
        *avg = if *avg == 0.0 {
            v
        } else {
            *avg + Self::SMOOTH * (v - *avg)
        };
    }

    fn frame(&mut self, playing: bool) {
        let now = Instant::now();
        if playing && let Some(last) = self.last {
            Self::mix(&mut self.frame_dt, now.duration_since(last).as_secs_f64());
        }
        self.last = playing.then_some(now);
    }

    fn rendered(&mut self, secs: f64) {
        Self::mix(&mut self.render, secs);
    }

    /// Images par seconde affichées.
    pub fn fps(&self) -> f64 {
        if self.frame_dt > 0.0 {
            1.0 / self.frame_dt
        } else {
            0.0
        }
    }
}

impl State {
    fn new(doc: Document, gpu: Option<frames::Gpu>) -> Self {
        let renderer = gpu.as_ref().and_then(|g| {
            kinetik_render::Renderer::from_device(
                g.device.clone(),
                g.queue.clone(),
                "eframe".into(),
                std::env::var("KINETIK_SYSTEM_FONTS").map_or(true, |v| v != "0"),
            )
            .ok()
        });
        let mut s = Self {
            doc,
            time: 0.0,
            playing: false,
            play_anchor: None,
            work_area: None,
            tool: Tool::Select,
            snapping: true,
            safe_zones: false,
            gpu,
            renderer,
            frames: frames::FrameCache::new(1 << 30),
            prefetch: None,
            snapshot: None,
            snapshot_hash: None,
            resolution: None,
            view_zoom: 1.0,
            bounds: (None, Vec::new()),
            music: None,
            viewer: viewer::ViewerState::default(),
            timeline: timeline::TimelineState::default(),
            graph: graph::GraphState::default(),
            clipboard: Vec::new(),
            palette: None,
            comp_settings: false,
            assistant: None,
            words: None,
            rename: None,
            workspace: None,
            segment: None,
            segment_prompt: false,
            roto_alt: false,
            hits_job: None,
            thumbs: thumbs::Thumbs::default(),
            library: library::LibraryState::default(),
            cutting: cutting::CutState::default(),
            anime_edit: None,
            status: None,
            queue: export::RenderQueue::default(),
            autosave: Autosave::new(Autosave::default_dir()),
            last_key: None,
            preview: None,
            preview_counter: 0,
            focus_text: false,
            pending: Vec::new(),
            perf: Perf::default(),
        };
        s.document_loaded();
        s
    }

    /// Après ouverture : identifiants de calques, musique.
    pub(crate) fn document_loaded(&mut self) {
        for comp in self.doc.project.comps.values_mut() {
            let mut next = comp.next_layer_id().0;
            for l in &mut comp.layers {
                if l.id.is_none() {
                    l.id = Some(LayerId(next));
                    next += 1;
                }
            }
        }
        if let (Some(r), Some(dir)) = (
            self.renderer.as_mut(),
            self.doc.path.as_ref().and_then(|p| p.parent()),
        ) {
            r.set_project_dir(dir);
        }
        self.prefetch = None;
        self.snapshot = None;
        self.time = 0.0;
        self.playing = false;
        self.work_area = None;
        self.timeline = timeline::TimelineState::default();
        self.load_music();
    }

    fn project_dir(&self) -> PathBuf {
        self.doc
            .path
            .as_ref()
            .and_then(|p| p.parent())
            .map_or_else(|| PathBuf::from("."), Path::to_owned)
    }

    /// (Re)charge la musique de la composition active si elle a changé.
    fn load_music(&mut self) {
        let path = self
            .doc
            .comp()
            .and_then(|c| c.audio.as_ref())
            .and_then(|a| {
                self.doc
                    .project
                    .assets
                    .get(&a.asset)
                    .map(|asset| self.project_dir().join(&asset.path))
            });
        match path {
            Some(p) if self.music.as_ref().is_none_or(|m| m.path != p) => {
                self.music = Some(audio::Music::load(&p));
            }
            None => self.music = None,
            _ => {}
        }
    }

    pub fn set_status(&mut self, msg: impl Into<String>) {
        self.status = Some((msg.into(), Instant::now()));
    }

    pub fn fps(&self) -> kinetik_core::FrameRate {
        self.doc.comp().map(|c| c.fps).unwrap_or_default()
    }

    pub fn duration(&self) -> f64 {
        self.doc.comp().map_or(10.0, |c| c.duration)
    }

    pub fn tempo(&self) -> Option<kinetik_core::Tempo> {
        self.doc.comp().and_then(|c| c.tempo)
    }

    /// Temps calé sur l'image la plus proche.
    pub fn frame_time(&self, t: f64) -> f64 {
        let fps = self.fps();
        fps.frame_to_time(fps.time_to_frame(t))
    }

    /// Place la tête de lecture (sans lecture).
    pub fn seek(&mut self, t: f64) {
        let t = self.frame_time(t.clamp(0.0, self.duration()));
        self.time = t;
        if self.playing {
            self.start_playback();
        }
    }

    /// Décalage du fichier audio : temps du fichier = temps de comp + décalage.
    fn audio_offset(&self) -> Option<f64> {
        self.doc
            .comp()
            .and_then(|c| c.audio.as_ref())
            .map(|a| a.start_in_file)
    }

    /// Scrubbing audio au temps courant.
    pub fn scrub_audio(&mut self) {
        let frame = self.fps().frame_duration();
        if let (Some(off), Some(m)) = (self.audio_offset(), self.music.as_mut()) {
            m.scrub(self.time + off, frame);
        }
    }

    fn start_playback(&mut self) {
        self.play_anchor = Some((Instant::now(), self.time));
        let off = self.audio_offset();
        if let (Some(off), Some(m)) = (off, self.music.as_mut())
            && self.time + off >= 0.0
        {
            m.play(self.time + off);
        }
    }

    pub fn toggle_play(&mut self) {
        self.playing = !self.playing;
        if self.playing {
            let (a, b) = self.work_range();
            if self.time >= b - 1e-6 {
                self.time = a;
            }
            self.start_playback();
        } else {
            self.play_anchor = None;
            if let Some(m) = self.music.as_mut() {
                m.pause();
            }
            self.time = self.frame_time(self.time);
        }
    }

    /// Zone lue : zone de travail ou toute la comp.
    pub fn work_range(&self) -> (f64, f64) {
        self.work_area.unwrap_or((0.0, self.duration()))
    }

    /// Avance la lecture : l'horloge audio fait foi (sinon l'horloge murale).
    fn advance_playback(&mut self) {
        if !self.playing {
            return;
        }
        let off = self.audio_offset();
        let audio_t = match (off, self.music.as_ref()) {
            (Some(off), Some(m)) => m.time().map(|ft| ft - off),
            _ => None,
        };
        let t = audio_t.unwrap_or_else(|| {
            self.play_anchor
                .map_or(self.time, |(at, t0)| t0 + at.elapsed().as_secs_f64())
        });
        let (a, b) = self.work_range();
        if t >= b {
            // Boucle sur la zone de travail.
            self.time = a;
            self.start_playback();
        } else {
            self.time = t.max(a.min(t));
        }
    }

    /// Calque de la sélection (le premier).
    pub fn selected_layer(&self) -> Option<usize> {
        self.doc.selection.first_layer()
    }

    /// Résolution effective du viewer : choisie, ou automatique (AE : la résolution suit le
    /// grossissement ; à 50 % ou moins, une image en demi-résolution a autant de pixels que
    /// l'écran).
    pub fn effective_resolution(&self) -> kinetik_render::Resolution {
        use kinetik_render::Resolution;
        self.resolution.unwrap_or_else(|| {
            let d = (1.0 / self.view_zoom.max(0.01) + 1e-3).floor();
            match d as u32 {
                0 | 1 => Resolution::Full,
                2 => Resolution::Half,
                3 => Resolution::Third,
                _ => Resolution::Quarter,
            }
        })
    }

    /// Rend (ou reprend du cache) l'image courante pour le viewer. Pendant la lecture, les fils
    /// de pré-rendu préparent les images suivantes ; si l'image n'est pas prête mais en cours,
    /// la précédente reste affichée (l'audio fait foi, la lecture ne bloque pas).
    pub fn viewer_texture(&mut self) -> Result<(egui::TextureId, (u32, u32)), String> {
        let scale = self.effective_resolution().scale();
        let (Some(gpu), Some(renderer)) = (self.gpu.as_ref(), self.renderer.as_mut()) else {
            return Err("GPU indisponible".into());
        };
        let comp = self.doc.comp().ok_or("aucune composition")?;
        let size = comp.size;
        let fps = comp.fps;
        let (project, preview, time) = match &self.preview {
            Some(p) => (&p.project, p.id, p.time()),
            None => (&self.doc.project, 0, self.time),
        };
        let key = frames::CacheKey {
            revision: self.doc.revision,
            comp: self.doc.comp_id.clone(),
            size: kinetik_render::scaled_size(size, scale),
            scale,
            preview,
        };
        let frame = fps.time_to_frame(time);
        let t = fps.frame_to_time(frame);
        let prefetching = self.playing && preview == 0;
        if let Some(pf) = self.prefetch.as_mut() {
            pf.collect(gpu, &mut self.frames);
        }
        if prefetching
            && !self.frames.contains(&key, frame)
            && self
                .prefetch
                .as_ref()
                .is_some_and(|p| p.is_in_flight(frame))
            && let Some(id) = self.frames.nearest_before(&key, frame)
        {
            self.schedule_prefetch(&key, frame);
            return Ok((id, size));
        }
        let before = self.frames.renders;
        let start = Instant::now();
        let id = self.frames.frame(gpu, renderer, project, &key, frame, t)?;
        if self.frames.renders != before {
            self.perf.rendered(start.elapsed().as_secs_f64());
        }
        if prefetching {
            self.schedule_prefetch(&key, frame);
        }
        Ok((id, size))
    }

    /// Demande aux fils de pré-rendu les images qui suivent `frame` dans la zone lue (en
    /// boucle), comme la RAM preview d'AE.
    fn schedule_prefetch(&mut self, key: &frames::CacheKey, frame: i64) {
        let fps = self.fps();
        let (a, b) = self.work_range();
        let dir = self.project_dir();
        let (Some(gpu), Some(renderer)) = (self.gpu.as_ref(), self.renderer.as_ref()) else {
            return;
        };
        let prefetch = self.prefetch.get_or_insert_with(|| {
            let workers = kinetik_render::parallel::default_threads()
                .saturating_sub(1)
                .max(1);
            frames::Prefetch::new(renderer, &gpu.device, &gpu.queue, workers)
        });
        if prefetch.workers() == 0 {
            return;
        }
        let revision = self.doc.revision;
        let project = match &self.snapshot {
            Some((r, p)) if *r == revision => std::sync::Arc::clone(p),
            _ => {
                let p = std::sync::Arc::new(self.doc.project.clone());
                self.snapshot = Some((revision, std::sync::Arc::clone(&p)));
                p
            }
        };
        // Empreinte du projet pour le cache disque, une fois par révision.
        let hash = match self.snapshot_hash {
            Some((r, h)) if r == revision => h,
            _ => {
                let h = kinetik_render::cache::project_hash(&project, Some(&dir));
                self.snapshot_hash = Some((revision, h));
                h
            }
        };
        let (fa, fb) = (
            fps.time_to_frame(a),
            fps.time_to_frame(b).max(fps.time_to_frame(a) + 1),
        );
        let span = fb - fa;
        let ahead = (prefetch.workers() as i64 * 6).min(span);
        let frames = (1..=ahead).map(|k| {
            let f = fa + (frame + k - fa).rem_euclid(span);
            (f, fps.frame_to_time(f))
        });
        prefetch.request(&self.frames, key, &project, Some(hash), frames);
    }

    /// Boîtes des calques à l'instant courant (repère de chaque calque).
    pub fn layer_bounds(&mut self) -> Vec<Option<kinetik_render::kurbo::Rect>> {
        let frame = self.fps().time_to_frame(self.time);
        let key = Some((self.doc.revision, frame));
        let t = self.frame_time(self.time);
        if self.bounds.0 != key
            && let Some(r) = self.renderer.as_mut()
        {
            self.bounds = (key, r.layer_bounds(&self.doc.project, &self.doc.comp_id, t));
        }
        self.bounds.1.clone()
    }

    /// Images en cache (indicateur de la timeline).
    pub fn cached_frames(&self) -> Vec<i64> {
        self.frames.cached_frames().collect()
    }

    /// Demande l'exécution d'une action (depuis un panneau).
    pub fn request(&mut self, a: Action) {
        self.pending.push(a);
    }

    pub fn new_preview_id(&mut self) -> u64 {
        self.preview_counter += 1;
        self.preview_counter
    }
}

/// Aperçu d'un preset survolé : projet modifié, joué en boucle.
#[derive(Debug, Clone)]
pub struct Preview {
    pub project: Project,
    pub id: u64,
    /// Preset survolé (identifiant RON).
    pub ident: &'static str,
    pub start: f64,
    pub len: f64,
    pub since: Instant,
}

impl Preview {
    fn time(&self) -> f64 {
        self.start + self.since.elapsed().as_secs_f64() % self.len.max(0.1)
    }
}

impl std::fmt::Debug for State {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("State")
            .field("comp", &self.doc.comp_id)
            .field("time", &self.time)
            .field("playing", &self.playing)
            .finish_non_exhaustive()
    }
}

/// Capture de contrôle (`KINETIK_SCREENSHOT=fichier.png`) : importe les fichiers de
/// `KINETIK_SCREENSHOT_IMPORT` (comme un glisser-déposer), exécute les actions de
/// `KINETIK_SCREENSHOT_ACTIONS` (noms séparés par des virgules, après avoir placé la tête de
/// lecture à `KINETIK_SCREENSHOT_TIME` s), écrit la fenêtre après
/// `KINETIK_SCREENSHOT_FRAMES` images (40 par défaut), affiche la cadence de lecture et quitte.
#[derive(Debug)]
struct Screenshot {
    path: PathBuf,
    frames: u32,
    at: u32,
    actions: Vec<Action>,
}

impl Screenshot {
    fn from_env() -> Option<Self> {
        let path = PathBuf::from(std::env::var_os("KINETIK_SCREENSHOT")?);
        let actions = std::env::var("KINETIK_SCREENSHOT_ACTIONS")
            .unwrap_or_default()
            .split(',')
            .filter_map(|name| {
                Action::ALL
                    .iter()
                    .copied()
                    .find(|a| format!("{a:?}") == name.trim())
            })
            .collect();
        let at = std::env::var("KINETIK_SCREENSHOT_FRAMES")
            .ok()
            .and_then(|n| n.parse().ok())
            .unwrap_or(40);
        Some(Self {
            path,
            frames: 0,
            at,
            actions,
        })
    }

    fn tick(&mut self, ctx: &egui::Context, s: &mut State) {
        self.frames += 1;
        ctx.request_repaint_after(std::time::Duration::from_millis(30));
        ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaintWhileHidden);
        if self.frames == 3 {
            // Fichiers importés comme par glisser-déposer (chemins séparés par « : »).
            if let Some(list) = std::env::var_os("KINETIK_SCREENSHOT_IMPORT") {
                for p in std::env::split_paths(&list) {
                    s.import_path(&p);
                }
            }
            // Tête de lecture placée avant les actions (`KINETIK_SCREENSHOT_TIME`, s).
            if let Some(t) = std::env::var("KINETIK_SCREENSHOT_TIME")
                .ok()
                .and_then(|t| t.parse::<f64>().ok())
            {
                s.time = t;
            }
            for a in self.actions.drain(..) {
                s.run(a, ctx);
            }
        }
        if self.frames == self.at {
            if s.playing {
                eprintln!(
                    "lecture : {:.1} i/s, rendu {:.2} ms, {} rendus",
                    s.perf.fps(),
                    s.perf.render * 1000.0,
                    s.frames.renders
                );
            }
            let path = self.path.clone();
            let c = ctx.clone();
            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(
                egui::ScreenshotCallback::new(move |img| {
                    let mut out = kinetik_render::Image::new(
                        img.resolution()[0] as u32,
                        img.resolution()[1] as u32,
                    );
                    for (o, p) in out.pixels.chunks_exact_mut(4).zip(img.pixels()) {
                        o.copy_from_slice(&p.to_srgba_unmultiplied());
                    }
                    if let Err(e) = kinetik_export::write_png(&path, &out) {
                        eprintln!("capture : {e}");
                    }
                    c.send_viewport_cmd(egui::ViewportCommand::Close);
                }),
            ));
        }
    }
}

/// Application.
pub struct KinetikApp {
    dock: DockState<Tab>,
    state: State,
    screenshot: Option<Screenshot>,
}

impl std::fmt::Debug for KinetikApp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("KinetikApp").finish_non_exhaustive()
    }
}

fn layout_path() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    // Nom changé avec les espaces de travail façon AE : l'ancienne disposition est ignorée.
    Some(base.join("kinetik").join("disposition-3.ron"))
}

/// Disposition par défaut (espace de travail « Par défaut » d'AE).
pub fn default_layout() -> DockState<Tab> {
    workspace::Workspace::Default.layout()
}

impl KinetikApp {
    pub fn new(cc: &eframe::CreationContext<'_>, path: Option<PathBuf>) -> Self {
        theme::apply(&cc.egui_ctx);
        let gpu = cc.wgpu_render_state.as_ref().map(|rs| frames::Gpu {
            device: rs.device.clone(),
            queue: rs.queue.clone(),
            egui: rs.renderer.clone(),
        });
        let mut status = None;
        let doc = match path {
            Some(p) => match Document::open(&p) {
                Ok(d) => d,
                Err(e) => {
                    status = Some(e.to_string());
                    Document::default()
                }
            },
            None => Document::default(),
        };
        let dock = layout_path()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|s| ron::from_str(&s).ok())
            .unwrap_or_else(default_layout);
        let mut state = State::new(doc, gpu);
        if let Some(s) = status {
            state.set_status(s);
        }
        if state.renderer.is_none() {
            state.set_status("Rendu GPU indisponible (Vulkan requis)");
        }
        Self {
            dock,
            state,
            screenshot: Screenshot::from_env(),
        }
    }

    fn save_layout(&self) {
        if let Some(p) = layout_path()
            && let Ok(s) = ron::to_string(&self.dock)
        {
            if let Some(dir) = p.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            let _ = std::fs::write(p, s);
        }
    }
}

struct Panels<'a> {
    state: &'a mut State,
}

impl TabViewer for Panels<'_> {
    type Tab = Tab;

    fn id(&mut self, tab: &mut Tab) -> egui::Id {
        egui::Id::unique(*tab)
    }

    fn title(&mut self, tab: &mut Tab) -> egui::WidgetText {
        tab.title().into()
    }

    fn ui(&mut self, ui: &mut egui::Ui, tab: &mut Tab) {
        match tab {
            Tab::Project => panels::project(ui, self.state),
            Tab::Viewer => viewer::ui(ui, self.state),
            Tab::Timeline => timeline::ui(ui, self.state),
            Tab::Properties => panels::properties(ui, self.state),
            Tab::Presets => panels::presets(ui, self.state),
            Tab::History => panels::history(ui, self.state),
            Tab::Preview => workspace::preview(ui, self.state),
            Tab::Info => workspace::info(ui, self.state),
            Tab::Learn => learn::panel(ui, self.state),
            Tab::Library => library::panel(ui, self.state),
            Tab::Cutting => cutting::panel(ui, self.state),
        }
    }

    fn is_closeable(&self, tab: &Tab) -> bool {
        !matches!(tab, Tab::Viewer | Tab::Timeline | Tab::Cutting)
    }

    fn scroll_bars(&self, tab: &Tab) -> [bool; 2] {
        match tab {
            Tab::Viewer | Tab::Timeline | Tab::Cutting => [false, false],
            _ => [false, true],
        }
    }
}

impl eframe::App for KinetikApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Capture de contrôle : tourne même si la fenêtre est masquée (la demande de capture
        // force le dessin d'une image).
        if let Some(shot) = self.screenshot.as_mut() {
            shot.tick(ctx, &mut self.state);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let s = &mut self.state;
        s.poll(&ctx);
        s.advance_playback();
        s.perf.frame(s.playing);
        if s.playing
            || s.queue.busy()
            || s.segment.is_some()
            || s.hits_job.is_some()
            || s.library.shots.is_some()
            || s.music
                .as_ref()
                .is_some_and(|m| m.is_loading() || m.is_analyzing())
        {
            ctx.request_repaint();
        }
        s.keyboard(&ctx);
        // Glisser-déposer de fichiers sur la fenêtre : importés dans la comp active.
        let (dropped, hovering) = ctx.input(|i| {
            (
                i.raw
                    .dropped_files
                    .iter()
                    .map(|f| f.path().to_path_buf())
                    .collect::<Vec<_>>(),
                !i.raw.hovered_files.is_empty(),
            )
        });
        for p in &dropped {
            s.import_path(p);
        }
        if hovering {
            let rect = ctx.content_rect();
            let painter = ctx.layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::unique("dépôt"),
            ));
            painter.rect_filled(rect, 0.0, egui::Color32::from_black_alpha(150));
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "Déposez pour importer (vidéo, image, musique, SVG)",
                egui::FontId::proportional(26.0),
                egui::Color32::WHITE,
            );
        }

        if let Some(w) = s.workspace.take() {
            self.dock = w.layout();
        }
        egui::Panel::top("menus").show(ui, |ui| menus(ui, s, &mut self.dock));
        egui::Panel::top("outils").show(ui, |ui| tools_row(ui, s, &mut self.dock));
        egui::Panel::bottom("statut").show(ui, |ui| status_bar(ui, s));
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ui, |ui| {
                DockArea::new(&mut self.dock)
                    .show_leaf_collapse_buttons(false)
                    .show_inside(ui, &mut Panels { state: s });
            });
        panels::windows(&ctx, s);
        assistant::window(&ctx, s);
        learn::words_window(&ctx, s);
        segment::window(&ctx, s);
        library::anime_window(&ctx, s);
        context::rename_window(&ctx, s);
        export::window(&ctx, s);
        palette_window(&ctx, s);
        while let Some(a) = (!s.pending.is_empty()).then(|| s.pending.remove(0)) {
            s.run(a, &ctx);
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(format!(
            "{} — Kinetik",
            s.doc.title()
        )));
    }

    fn on_exit(&mut self) {
        self.save_layout();
        if self.state.doc.is_dirty() {
            let _ = self.state.autosave.write(&self.state.doc);
        }
    }
}

fn menu_item(ui: &mut egui::Ui, s: &mut State, a: Action) {
    let b = egui::Button::new(a.label()).shortcut_text(a.shortcut_text());
    if ui.add(b).clicked() {
        s.request(a);
        ui.close();
    }
}

fn menus(ui: &mut egui::Ui, s: &mut State, dock: &mut DockState<Tab>) {
    egui::MenuBar::new().ui(ui, |ui| {
        ui.menu_button("Fichier", |ui| {
            for a in [
                Action::NewProject,
                Action::Open,
                Action::Save,
                Action::SaveAs,
            ] {
                menu_item(ui, s, a);
            }
            ui.separator();
            menu_item(ui, s, Action::ImportFile);
            menu_item(ui, s, Action::ImportAudio);
            menu_item(ui, s, Action::ImportSvg);
            menu_item(ui, s, Action::Assistant);
            menu_item(ui, s, Action::AnimeEdit);
            menu_item(ui, s, Action::Export);
            menu_item(ui, s, Action::RenderQueue);
        });
        ui.menu_button("Édition", |ui| {
            let undo = format!("Annuler {}", s.doc.history.undo_label().unwrap_or(""));
            if ui
                .add_enabled(
                    s.doc.history.can_undo(),
                    egui::Button::new(undo).shortcut_text(Action::Undo.shortcut_text()),
                )
                .clicked()
            {
                s.request(Action::Undo);
                ui.close();
            }
            if ui
                .add_enabled(
                    s.doc.history.can_redo(),
                    egui::Button::new("Rétablir").shortcut_text(Action::Redo.shortcut_text()),
                )
                .clicked()
            {
                s.request(Action::Redo);
                ui.close();
            }
            ui.separator();
            for a in [
                Action::Copy,
                Action::Paste,
                Action::Duplicate,
                Action::Split,
                Action::Delete,
            ] {
                menu_item(ui, s, a);
            }
            ui.separator();
            menu_item(ui, s, Action::SelectAll);
            menu_item(ui, s, Action::DeselectAll);
            ui.separator();
            menu_item(ui, s, Action::Palette);
        });
        ui.menu_button("Composition", |ui| {
            for a in [Action::CompSettings, Action::DetectTempo, Action::AddMarker] {
                menu_item(ui, s, a);
            }
        });
        ui.menu_button("Calque", |ui| {
            for a in [
                Action::NewText,
                Action::NewShape,
                Action::NewZigzag,
                Action::NewSolid,
                Action::NewNull,
                Action::NewAdjustment,
            ] {
                menu_item(ui, s, a);
            }
            particles_menu(ui, s);
            ui.separator();
            context::effect_menu(ui, s);
            menu_item(ui, s, Action::ShowEffects);
            menu_item(ui, s, Action::SegmentLayer);
            ui.separator();
            menu_item(ui, s, Action::Rename);
            ui.menu_button("Transformer", |ui| {
                for a in [
                    Action::CenterLayer,
                    Action::CenterAnchor,
                    Action::FitToComp,
                    Action::ResetTransform,
                ] {
                    menu_item(ui, s, a);
                }
            });
            ui.menu_button("Commutateurs", |ui| {
                for a in [
                    Action::ToggleVisible,
                    Action::ToggleSolo,
                    Action::ToggleLock,
                    Action::ToggleMotionBlur,
                    Action::Toggle3D,
                ] {
                    menu_item(ui, s, a);
                }
            });
            ui.menu_button("Temps", |ui| {
                for a in [
                    Action::TimeRemap,
                    Action::VelocityRamp,
                    Action::FrameMix,
                    Action::PixelMotion,
                ] {
                    menu_item(ui, s, a);
                }
            });
            ui.separator();
            for a in [
                Action::TrimIn,
                Action::TrimOut,
                Action::MoveInHere,
                Action::MoveOutHere,
            ] {
                menu_item(ui, s, a);
            }
        });
        ui.menu_button("Animation", |ui| {
            for a in [
                Action::EasyEase,
                Action::EaseIn,
                Action::EaseOut,
                Action::LinearKeys,
                Action::HoldKeys,
                Action::ToggleGraph,
            ] {
                menu_item(ui, s, a);
            }
            ui.separator();
            ui.label(egui::RichText::new("Rythme").weak());
            for a in [
                Action::WordsOnBeats,
                Action::SequenceBeats,
                Action::SnapToBeat,
                Action::PulseBeat,
                Action::PulseBass,
                Action::BeatShake,
                Action::DetectHits,
                Action::AutoMontage,
            ] {
                menu_item(ui, s, a);
            }
        });
        ui.menu_button("Affichage", |ui| {
            for a in [
                Action::FitViewer,
                Action::SafeZones,
                Action::Snapping,
                Action::ShowWaveform,
                Action::TransparencyGrid,
            ] {
                menu_item(ui, s, a);
            }
            ui.menu_button("Résolution", |ui| {
                for a in [
                    Action::ResAuto,
                    Action::ResFull,
                    Action::ResHalf,
                    Action::ResThird,
                    Action::ResQuarter,
                ] {
                    menu_item(ui, s, a);
                }
            });
            ui.separator();
            ui.menu_button("Espace de travail", |ui| {
                for a in [
                    Action::WorkspaceDefault,
                    Action::WorkspaceAnimation,
                    Action::WorkspaceLearn,
                    Action::WorkspaceMinimal,
                    Action::WorkspaceCutting,
                ] {
                    menu_item(ui, s, a);
                }
            });
            if ui.button("Réinitialiser l'espace de travail").clicked() {
                *dock = default_layout();
                ui.close();
            }
            for tab in [
                Tab::Project,
                Tab::Properties,
                Tab::Presets,
                Tab::History,
                Tab::Preview,
                Tab::Info,
                Tab::Learn,
                Tab::Library,
                Tab::Cutting,
            ] {
                if dock.find_tab(&tab).is_none()
                    && ui.button(format!("Afficher {}", tab.title())).clicked()
                {
                    dock.push_to_focused_leaf(tab);
                    ui.close();
                }
            }
        });
    });
}

/// Barre d'outils d'AE : outils à gauche, magnétisme, espaces de travail à droite.
fn tools_row(ui: &mut egui::Ui, s: &mut State, dock: &mut DockState<Tab>) {
    ui.horizontal(|ui| {
        viewer::tools_bar(ui, s);
        ui.separator();
        ui.toggle_value(&mut s.snapping, "📌 Magnétisme")
            .on_hover_text(
                "Aligne keyframes et calques sur les temps, images et marqueurs (Ctrl+Maj+;)",
            );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            workspace::workspaces(ui, dock);
        });
    });
}

fn status_bar(ui: &mut egui::Ui, s: &mut State) {
    ui.horizontal(|ui| {
        let fps = s.fps();
        ui.monospace(crate::ruler::timecode(s.time, fps));
        if let Some(tempo) = s.tempo() {
            ui.separator();
            ui.monospace(format!(
                "mesure {}  ·  {:.2} BPM",
                crate::ruler::bar_beat_label(s.time, &tempo),
                tempo.bpm_at_beat(tempo.secs_to_beats(s.time))
            ));
        }
        ui.separator();
        ui.label(format!("Outil : {:?}", s.tool));
        if s.playing {
            ui.separator();
            let fps = s.perf.fps();
            let target = s.fps().fps();
            let color = if fps >= target * 0.97 {
                egui::Color32::from_rgb(120, 220, 120)
            } else {
                egui::Color32::from_rgb(255, 170, 60)
            };
            ui.colored_label(
                color,
                format!("{fps:.1} i/s · rendu {:.1} ms", s.perf.render * 1000.0),
            );
        }
        if let Some(m) = &s.music {
            ui.separator();
            if m.is_loading() {
                ui.spinner();
                ui.label("Décodage de la musique…");
            } else if m.is_analyzing() {
                ui.spinner();
                ui.label("Analyse du tempo…");
            } else if let Some(e) = &m.error {
                ui.colored_label(egui::Color32::from_rgb(255, 120, 80), e);
            }
        }
        if let Some(job) = &s.segment {
            ui.separator();
            let (done, total) = job.progress();
            let text = if job.is_download() {
                format!("Modèle : {done}/{total} Mo")
            } else {
                format!("Détourage : image {done}/{total}")
            };
            ui.add(
                egui::ProgressBar::new(done as f32 / total.max(1) as f32)
                    .desired_width(140.0)
                    .text(text),
            );
            if ui.link("Annuler").clicked() {
                segment::cancel(s);
            }
        }
        if s.hits_job.is_some() {
            ui.separator();
            ui.spinner();
            ui.label("Frappes et pistes…");
            if ui.link("Annuler").clicked() {
                hits::cancel(s);
            }
        }
        if let Some(p) = s.queue.progress() {
            ui.separator();
            ui.add(
                egui::ProgressBar::new(p)
                    .desired_width(160.0)
                    .show_percentage(),
            );
            if ui.link("Rendu").clicked() {
                s.queue.open = true;
            }
        }
        if let Some((msg, at)) = &s.status
            && at.elapsed().as_secs() < 8
        {
            ui.separator();
            ui.label(msg);
        }
    });
}

fn palette_window(ctx: &egui::Context, s: &mut State) {
    let Some((query, selected)) = s.palette.as_mut() else {
        return;
    };
    let mut close = false;
    let mut run = None;
    egui::Modal::new(egui::Id::unique("palette")).show(ctx, |ui| {
        ui.set_width(460.0);
        let edit = ui.add(
            egui::TextEdit::singleline(query)
                .hint_text("Rechercher une commande…")
                .desired_width(f32::INFINITY),
        );
        edit.request_focus();
        let labels: Vec<&str> = Action::ALL.iter().map(|a| a.label()).collect();
        let hits = crate::palette::search(query, labels.iter().copied());
        let (up, down, enter, esc) = ui.input(|i| {
            (
                i.key_pressed(egui::Key::ArrowUp),
                i.key_pressed(egui::Key::ArrowDown),
                i.key_pressed(egui::Key::Enter),
                i.key_pressed(egui::Key::Escape),
            )
        });
        if down {
            *selected = (*selected + 1).min(hits.len().saturating_sub(1));
        }
        if up {
            *selected = selected.saturating_sub(1);
        }
        *selected = (*selected).min(hits.len().saturating_sub(1));
        egui::ScrollArea::vertical()
            .max_height(360.0)
            .show(ui, |ui| {
                for (n, &i) in hits.iter().enumerate().take(40) {
                    let a = Action::ALL[i];
                    let text = format!("{}    {}", a.label(), a.shortcut_text());
                    if ui.selectable_label(n == *selected, text).clicked() {
                        run = Some(a);
                    }
                }
            });
        if enter && let Some(&i) = hits.get(*selected) {
            run = Some(Action::ALL[i]);
        }
        close = esc;
    });
    if let Some(a) = run {
        s.palette = None;
        s.request(a);
    } else if close {
        s.palette = None;
    }
}

impl State {
    /// Événements de fond : musique, analyse, export, sauvegarde automatique.
    fn poll(&mut self, ctx: &egui::Context) {
        if self.thumbs.poll(ctx) {
            ctx.request_repaint();
        }
        if let Some(m) = self.music.as_mut() {
            m.poll();
            if let Some(a) = m.analysis() {
                let off = self.audio_offset().unwrap_or(0.0);
                let bpm = a.grid.bpm;
                // Premier temps fort, ramené au temps de comp.
                let first_down =
                    a.grid.first_beat + f64::from(a.grid.downbeat_offset) * a.grid.period();
                let bar = a.grid.period() * f64::from(a.grid.beats_per_bar);
                let offset = (first_down - off).rem_euclid(bar);
                self.doc.edit("Détecter le tempo", |c| {
                    c.tempo = Some(kinetik_core::Tempo::new(
                        bpm,
                        (offset * 1e6).round() / 1e6,
                        4,
                    ));
                });
                self.set_status(format!(
                    "Tempo détecté : {bpm:.2} BPM, écart médian {:.1} ms",
                    a.median_abs_offset() * 1000.0
                ));
            }
        }
        export::poll(self);
        segment::poll(self);
        hits::poll(self);
        library::poll_shots(self);
        match self.autosave.tick(&self.doc) {
            Ok(Some(p)) => self.set_status(format!("Sauvegarde automatique : {}", p.display())),
            Err(e) => self.set_status(format!("Sauvegarde automatique impossible : {e}")),
            Ok(None) => {}
        }
    }

    /// Raccourcis clavier (hors saisie de texte).
    fn keyboard(&mut self, ctx: &egui::Context) {
        let typing = ctx.egui_wants_keyboard_input();
        let mut fired = Vec::new();
        ctx.input_mut(|i| {
            // Raccourcis avec modificateurs d'abord (Shift+F9 avant F9).
            let mut all: Vec<Action> = Action::ALL.to_vec();
            all.sort_by_key(|a| {
                std::cmp::Reverse(a.shortcut().map_or(0, |s| {
                    u8::from(s.modifiers.command)
                        + u8::from(s.modifiers.shift)
                        + u8::from(s.modifiers.alt)
                }))
            });
            for a in all {
                if typing && !(a.is_global() && a.shortcut().is_some_and(|s| s.modifiers.command)) {
                    continue;
                }
                if let Some(sc) = a.shortcut()
                    && i.consume_shortcut(&sc)
                {
                    fired.push(a);
                }
            }
            if !typing {
                for e in &i.events {
                    if let egui::Event::Text(t) = e
                        && t == "*"
                    {
                        fired.push(Action::AddMarker);
                    }
                }
            }
        });
        // Pointeur sur la bibliothèque : I et O posent les points du clip affiché (AE : moniteur
        // source de Premiere).
        if self.library.hovered && self.library.selected.is_some() {
            fired.retain(|a| match a {
                Action::LayerIn => {
                    library::set_mark(self, false);
                    false
                }
                Action::LayerOut => {
                    library::set_mark(self, true);
                    false
                }
                _ => true,
            });
        }
        for a in fired {
            // Doubles frappes : UU (propriétés modifiées), LL (forme d'onde).
            let key = match a {
                Action::ShowAnimated => Some(egui::Key::U),
                _ => None,
            };
            let double = key.is_some_and(|k| {
                self.last_key
                    .is_some_and(|(lk, at)| lk == k && at.elapsed().as_millis() < 400)
            });
            self.last_key = key.map(|k| (k, Instant::now()));
            if double && a == Action::ShowAnimated {
                self.reveal_modified();
                continue;
            }
            self.run(a, ctx);
        }
        if !typing {
            // LL : la touche L n'a pas d'autre usage.
            let l = ctx.input(|i| i.key_pressed(egui::Key::L) && i.modifiers.is_none());
            if l {
                if self
                    .last_key
                    .is_some_and(|(k, at)| k == egui::Key::L && at.elapsed().as_millis() < 400)
                {
                    self.run(Action::ShowWaveform, ctx);
                    self.last_key = None;
                } else {
                    self.last_key = Some((egui::Key::L, Instant::now()));
                }
            }
        }
    }

    /// UU : propriétés dont la valeur diffère du défaut ou animées.
    fn reveal_modified(&mut self) {
        let Some(comp) = self.doc.comp() else { return };
        let default = kinetik_core::Transform::default();
        let mut reveal = HashMap::new();
        for &i in &self.doc.selection.layers {
            let Some(l) = comp.layers.get(i) else {
                continue;
            };
            let mut ids = edit::animated_props(l);
            for f in TransformField::ALL {
                let id = PropId::Transform(f);
                let differs = match f {
                    TransformField::Anchor => l.transform.anchor != default.anchor,
                    TransformField::Position => l.transform.position != default.position,
                    TransformField::Scale => l.transform.scale != default.scale,
                    TransformField::Rotation => l.transform.rotation != default.rotation,
                    TransformField::Opacity => l.transform.opacity != default.opacity,
                };
                if differs && !ids.contains(&id) {
                    ids.push(id);
                }
            }
            if let Some(id) = l.id {
                reveal.insert(id, ids);
            }
        }
        self.timeline.reveal(reveal);
    }

    /// E (AE) : les paramètres des effets des calques sélectionnés.
    fn reveal_effects(&mut self) {
        let Some(comp) = self.doc.comp() else { return };
        let reveal = self
            .doc
            .selection
            .layers
            .iter()
            .filter_map(|&i| comp.layers.get(i))
            .filter_map(|l| {
                let ids: Vec<PropId> = props::prop_ids(l)
                    .into_iter()
                    .filter(|id| matches!(id, PropId::Effect { .. }))
                    .collect();
                Some((l.id?, ids))
            })
            .collect();
        self.timeline.reveal(reveal);
    }

    /// Ajoute l'effet décrit en RON aux calques sélectionnés et l'affiche dans la timeline.
    pub fn add_effect(&mut self, label: &str, src: &str) {
        let sel: Vec<usize> = self.doc.selection.layers.iter().copied().collect();
        let Some(effect) = edit::new_effect(src) else {
            return;
        };
        if sel.is_empty() {
            self.set_status("Sélectionnez un calque (ou créez un calque d'effets, Ctrl+Alt+Y)");
            return;
        }
        self.doc.edit(&format!("Effet : {label}"), |c| {
            for &i in &sel {
                if let Some(l) = c.layers.get_mut(i) {
                    l.effects.push(effect.clone());
                }
            }
        });
        self.reveal_effects();
    }

    /// Montre une seule propriété du transform sur les calques sélectionnés (P, S, R, T, A).
    fn reveal_transform(&mut self, f: TransformField) {
        let Some(comp) = self.doc.comp() else { return };
        let reveal = self
            .doc
            .selection
            .layers
            .iter()
            .filter_map(|&i| comp.layers.get(i).and_then(|l| l.id))
            .map(|id| (id, vec![PropId::Transform(f)]))
            .collect();
        self.timeline.reveal(reveal);
    }

    /// Keyframes sélectionnées, groupées par (calque, propriété).
    fn selected_keys_by_prop(&self) -> Vec<(usize, PropId, Vec<usize>)> {
        let mut out: Vec<(usize, PropId, Vec<usize>)> = Vec::new();
        for k in &self.doc.selection.keys {
            match out.last_mut() {
                Some((l, p, keys)) if *l == k.layer && *p == k.prop => keys.push(k.key),
                _ => out.push((k.layer, k.prop.clone(), vec![k.key])),
            }
        }
        out
    }

    fn ease_selected(&mut self, kind: edit::EaseKind) {
        let groups = self.selected_keys_by_prop();
        if groups.is_empty() {
            self.set_status("Sélectionnez des keyframes pour appliquer l'Easy Ease");
            return;
        }
        self.doc.edit("Easy Ease", |c| {
            for (l, p, keys) in &groups {
                if let Some(prop) = c.layers.get_mut(*l).and_then(|l| props::prop_mut(l, p)) {
                    for &k in keys {
                        edit::easy_ease(prop, k, kind);
                    }
                }
            }
        });
    }

    fn copy_keys(&mut self) {
        let Some(comp) = self.doc.comp() else { return };
        let tempo = comp.tempo;
        let mut copied = Vec::new();
        for k in &self.doc.selection.keys {
            let Some(layer) = comp.layers.get(k.layer) else {
                continue;
            };
            let Some(p) = props::prop(layer, &k.prop) else {
                continue;
            };
            let (Some(clip), Some(&t)) =
                (p.key_clip(k.key), p.key_times(tempo.as_ref()).get(k.key))
            else {
                continue;
            };
            copied.push(CopiedKey {
                prop: k.prop.clone(),
                dt: t,
                clip,
            });
        }
        let t0 = copied.iter().map(|c| c.dt).fold(f64::INFINITY, f64::min);
        for c in &mut copied {
            c.dt -= t0;
        }
        let n = copied.len();
        self.clipboard = copied;
        self.set_status(format!("{n} keyframe(s) copiée(s)"));
    }

    fn paste_keys(&mut self) {
        let Some(i) = self.selected_layer() else {
            self.set_status("Sélectionnez un calque où coller");
            return;
        };
        let clips = self.clipboard.clone();
        let t = self.time;
        self.doc.edit("Coller des keyframes", |c| {
            let tempo = c.tempo;
            let Some(layer) = c.layers.get_mut(i) else {
                return;
            };
            let local = layer.local_time(t, tempo.as_ref());
            for k in &clips {
                if let Some(p) = props::prop_mut(layer, &k.prop) {
                    p.paste_key(&k.clip, local + k.dt, tempo.as_ref());
                }
            }
        });
    }

    fn delete_selection(&mut self) {
        let groups = self.selected_keys_by_prop();
        if !groups.is_empty() {
            self.doc.edit("Supprimer des keyframes", |c| {
                for (l, p, keys) in &groups {
                    if let Some(prop) = c.layers.get_mut(*l).and_then(|l| props::prop_mut(l, p)) {
                        for &k in keys.iter().rev() {
                            prop.remove_key(k);
                        }
                    }
                }
            });
            self.doc.selection.keys.clear();
            return;
        }
        let layers: Vec<usize> = self.doc.selection.layers.iter().copied().collect();
        if !layers.is_empty() {
            self.doc
                .edit("Supprimer des calques", |c| edit::delete_layers(c, &layers));
            self.doc.selection.clear();
        }
    }

    fn add_layer(
        &mut self,
        label: &str,
        make: impl FnOnce(&kinetik_core::Composition, f64) -> kinetik_core::Layer,
    ) {
        let t = self.time;
        if self
            .doc
            .edit(label, |c| {
                let l = make(c, t);
                edit::insert_layer(c, l)
            })
            .is_some()
        {
            self.doc.selection.only_layer(0);
        }
    }

    fn open_dialog(&mut self) {
        if let Some(p) = rfd::FileDialog::new()
            .add_filter("Projet Kinetik", &["kinetik"])
            .pick_file()
        {
            self.open_path(&p);
        }
    }

    /// Ouvre un projet.
    pub fn open_path(&mut self, p: &Path) {
        match Document::open(p) {
            Ok(d) => {
                self.doc = d;
                self.document_loaded();
                let n = self.doc.relinked.len();
                if n > 0 {
                    self.set_status(format!(
                        "{n} média(s) introuvable(s) retrouvé(s) ailleurs (nom ou empreinte) : \
                         enregistrez pour garder les nouveaux chemins"
                    ));
                }
            }
            Err(e) => self.set_status(e.to_string()),
        }
    }

    /// Affiche la composition `id` dans le viewer et la timeline.
    pub fn open_comp(&mut self, id: &str) {
        if self.doc.comp_id != id && self.doc.project.comps.contains_key(id) {
            self.doc.comp_id = id.to_owned();
            self.doc.selection.clear();
            self.load_music();
        }
    }

    /// Nouvelle composition (réglages par défaut), ouverte avec ses réglages.
    pub fn new_comp(&mut self) {
        let mut n = self.doc.project.comps.len() + 1;
        while self.doc.project.comps.contains_key(&format!("comp{n}")) {
            n += 1;
        }
        let id = format!("comp{n}");
        self.doc.edit_project("Nouvelle composition", |p| {
            let mut c = crate::doc::default_comp();
            c.name = format!("Comp {n}");
            p.comps.insert(id.clone(), c);
        });
        self.doc.comp_id = id;
        self.doc.selection.clear();
        self.comp_settings = true;
    }

    /// Chemin absolu du média de l'asset `id` (relatif au dossier du projet).
    pub fn media_path(&self, id: &str) -> Option<PathBuf> {
        let a = self.doc.project.assets.get(id)?;
        let p = PathBuf::from(&a.path);
        Some(if p.is_relative() {
            self.project_dir().join(p)
        } else {
            p
        })
    }

    /// Fils de pré-rendu actifs (0 avant la première lecture).
    pub fn prefetch_workers(&self) -> usize {
        self.prefetch.as_ref().map_or(0, frames::Prefetch::workers)
    }

    fn save(&mut self, ask: bool) {
        let path = if ask || self.doc.path.is_none() {
            rfd::FileDialog::new()
                .add_filter("Projet Kinetik", &["kinetik"])
                .set_file_name("projet.kinetik")
                .save_file()
        } else {
            self.doc.path.clone()
        };
        if let Some(p) = path {
            let p = if p.extension().is_none() {
                p.with_extension("kinetik")
            } else {
                p
            };
            match self.doc.save(Some(&p)) {
                Ok(()) => self.set_status(format!("Enregistré : {}", p.display())),
                Err(e) => self.set_status(e),
            }
        }
    }

    fn import_audio(&mut self) {
        let Some(p) = rfd::FileDialog::new()
            .add_filter("Audio", &["mp3", "wav", "flac", "m4a", "aac", "ogg", "mp4"])
            .pick_file()
        else {
            return;
        };
        self.attach_music_path(&p);
    }

    /// Fichier › Importer (Ctrl+I, comme AE) : un ou plusieurs fichiers, quel que soit le type.
    fn import_dialog(&mut self) {
        let Some(paths) = rfd::FileDialog::new()
            .add_filter(
                "Médias",
                &[
                    "mp4", "mov", "webm", "mkv", "avi", "m4v", "gif", "png", "jpg", "jpeg", "webp",
                    "bmp", "tif", "tiff", "mp3", "wav", "flac", "m4a", "aac", "ogg", "opus", "svg",
                    "kinetik",
                ],
            )
            .pick_files()
        else {
            return;
        };
        for p in paths {
            self.import_path(&p);
        }
    }

    /// Importe un fichier selon son type (menu Importer, glisser-déposer) : vidéo ou image →
    /// calque métrage au temps courant ; musique → musique de la comp ; SVG → calque de forme ;
    /// `.kinetik` → ouverture du projet.
    pub fn import_path(&mut self, p: &Path) {
        const AUDIO: [&str; 8] = ["mp3", "wav", "flac", "m4a", "aac", "ogg", "opus", "wma"];
        let ext = p
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        match ext.as_str() {
            "kinetik" => self.open_path(p),
            "svg" => match kinetik_io::svg_layer(p) {
                Ok(layer) => {
                    self.add_layer("Importer un SVG", |_, _| layer);
                    self.set_status(format!("SVG importé : {}", p.display()));
                }
                Err(e) => self.set_status(format!("{} : {e}", p.display())),
            },
            e if AUDIO.contains(&e) => self.attach_music_path(p),
            // Image numérotée suivie de ses voisines : toute la séquence (comme AE).
            "png" | "jpg" | "jpeg" | "webp" | "tif" | "tiff" | "exr" | "bmp"
                if kinetik_render::footage::sequence_pattern(p).is_some() =>
            {
                if let Some(pattern) = kinetik_render::footage::sequence_pattern(p) {
                    self.import_path(&pattern);
                }
            }
            _ => match kinetik_render::footage::probe(p) {
                Ok(info) => {
                    let media = edit::MediaFacts {
                        size: (info.width, info.height),
                        duration: info.fps.zip(info.frames).map(|(fps, n)| n as f64 / fps),
                    };
                    let comp_id = self.doc.comp_id.clone();
                    let dir = self
                        .doc
                        .path
                        .as_ref()
                        .and_then(|d| d.parent())
                        .map(Path::to_owned);
                    let t = self.frame_time(self.time);
                    let name = p.file_name().map(|n| n.to_string_lossy().into_owned());
                    let mut done = None;
                    self.doc.edit_project("Importer un métrage", |proj| {
                        done = edit::import_footage(proj, &comp_id, p, dir.as_deref(), media, t);
                    });
                    if let Some(id) = done {
                        self.doc.selection.only_layer(0);
                        self.library.selected = Some(id);
                        self.library.scrub = 0.0;
                        self.set_status(format!(
                            "Importé : {} ({}×{})",
                            name.unwrap_or_default(),
                            info.width,
                            info.height
                        ));
                    }
                }
                // Une vidéo sans image (fichier audio en .mp4, par exemple) devient la musique.
                Err(_) if ext == "mp4" || ext == "m4v" || ext == "webm" || ext == "mkv" => {
                    self.attach_music_path(p);
                }
                Err(e) => self.set_status(format!("Import impossible : {e}")),
            },
        }
    }

    fn attach_music_path(&mut self, p: &Path) {
        let comp_id = self.doc.comp_id.clone();
        self.doc.edit_project("Importer une musique", |proj| {
            crate::edit::attach_music(proj, &comp_id, p);
        });
        self.load_music();
        self.set_status("Musique importée : « Détecter le tempo » pour caler la grille");
    }

    fn import_svg(&mut self) {
        let Some(p) = rfd::FileDialog::new()
            .add_filter("SVG", &["svg"])
            .pick_file()
        else {
            return;
        };
        match kinetik_io::svg_layer(&p) {
            Ok(layer) => {
                self.add_layer("Importer un SVG", |_, _| layer);
                self.set_status(format!("SVG importé : {}", p.display()));
            }
            Err(e) => self.set_status(format!("{} : {e}", p.display())),
        }
    }

    /// Exécute une action.
    pub fn run(&mut self, a: Action, ctx: &egui::Context) {
        let tempo = self.tempo();
        let dur = self.duration();
        let t = self.time;
        let sel: Vec<usize> = self.doc.selection.layers.iter().copied().collect();
        match a {
            Action::NewProject => {
                self.doc = Document::default();
                self.document_loaded();
            }
            Action::Open => self.open_dialog(),
            Action::Save => self.save(false),
            Action::SaveAs => self.save(true),
            Action::Export => export::add_active_comp(self),
            Action::RenderQueue => self.queue.open = true,
            Action::CompSettings => self.comp_settings = true,
            Action::Assistant => self.assistant = Some(assistant::Form::default()),
            Action::AnimeEdit => self.anime_edit = Some(crate::anime_edit::Style::Energetic),
            Action::Undo => {
                if self.doc.undo() {
                    self.load_music();
                }
            }
            Action::Redo => {
                if self.doc.redo() {
                    self.load_music();
                }
            }
            Action::Copy => self.copy_keys(),
            Action::Paste => self.paste_keys(),
            Action::Delete => self.delete_selection(),
            Action::PlayPause => self.toggle_play(),
            Action::GoStart => self.seek(0.0),
            Action::GoEnd => self.seek(dur - self.fps().frame_duration()),
            Action::PrevFrame => self.seek(t - self.fps().frame_duration()),
            Action::NextFrame => self.seek(t + self.fps().frame_duration()),
            Action::PrevKey | Action::NextKey => {
                let Some(comp) = self.doc.comp() else { return };
                let layers: Vec<usize> = if sel.is_empty() {
                    (0..comp.layers.len()).collect()
                } else {
                    sel.clone()
                };
                let mut times: Vec<f64> = layers
                    .iter()
                    .filter_map(|&i| comp.layers.get(i))
                    .flat_map(|l| edit::layer_key_times(l, tempo.as_ref()))
                    .collect();
                times.sort_by(f64::total_cmp);
                if let Some(k) = edit::adjacent_key(&times, t, a == Action::NextKey) {
                    self.seek(k);
                }
            }
            Action::LayerIn | Action::LayerOut => {
                if let Some(l) = sel.first().and_then(|&i| self.doc.comp()?.layers.get(i)) {
                    let target = if a == Action::LayerIn {
                        l.in_time(tempo.as_ref())
                    } else {
                        l.out_time(tempo.as_ref(), dur) - self.fps().frame_duration()
                    };
                    self.seek(target);
                }
            }
            Action::WorkStart => {
                let (_, b) = self.work_range();
                self.work_area = Some((t.min(b), b));
            }
            Action::WorkEnd => {
                let (a0, _) = self.work_range();
                self.work_area = Some((a0, (t + self.fps().frame_duration()).max(a0)));
            }
            Action::TrimIn | Action::TrimOut | Action::MoveInHere | Action::MoveOutHere => {
                let frame = self.fps().frame_duration();
                self.doc.edit(a.label(), |c| {
                    let tempo = c.tempo;
                    let dur = c.duration;
                    for &i in &sel {
                        let Some(l) = c.layers.get_mut(i) else {
                            continue;
                        };
                        match a {
                            Action::TrimIn => edit::trim_in(l, t, tempo.as_ref()),
                            Action::TrimOut => edit::trim_out(l, t + frame, tempo.as_ref()),
                            Action::MoveInHere => edit::move_in_to(l, t, tempo.as_ref(), dur),
                            _ => edit::move_out_to(l, t + frame, tempo.as_ref(), dur),
                        }
                    }
                });
            }
            Action::Split => {
                let mut new_sel = BTreeSet::new();
                self.doc.edit("Diviser le calque", |c| {
                    for &i in sel.iter().rev() {
                        if let Some(j) = edit::split_layer(c, i, t) {
                            new_sel.insert(j);
                        }
                    }
                });
                self.doc.selection.layers = new_sel;
            }
            Action::PulseBass | Action::PulseBeat => {
                // Enveloppe des basses de la musique, ou pulsation exponentielle sur le temps.
                let code = if a == Action::PulseBass {
                    "k = 1 + 0.25*audio.amp(\"low\"); [value[0]*k, value[1]*k]"
                } else {
                    "k = 1 + 0.06*onBeat(); [value[0]*k, value[1]*k]"
                };
                self.doc.edit("Pulser", |c| {
                    for &i in &sel {
                        if let Some(l) = c.layers.get_mut(i) {
                            l.expressions
                                .insert("transform.scale".into(), code.to_owned());
                        }
                    }
                });
            }
            Action::DetectHits => hits::start(self),
            Action::AutoMontage => library::auto_montage(self),
            Action::BeatShake => {
                if self.doc.comp().is_some_and(|c| c.tempo.is_none()) {
                    self.set_status(
                        "Secousse sur les temps : attachez d'abord une musique (tempo)",
                    );
                } else {
                    let targets: Vec<usize> = sel.to_vec();
                    let mut k = None;
                    self.doc.edit("Secousse caméra", |c| {
                        k = Some(edit::beat_shake(c, &targets));
                    });
                    if let Some(k) = k {
                        self.doc.selection.only_layer(k);
                        self.set_status(
                            "Secousse caméra : réglez amplitude, rotation, zoom et amorti dans \
                             les effets du calque « Secousse caméra »",
                        );
                    }
                }
            }
            Action::Duplicate => {
                if let Some(&i) = sel.first() {
                    self.doc.edit("Dupliquer", |c| edit::duplicate_layer(c, i));
                    self.doc.selection.only_layer(i);
                }
            }
            Action::ShowPosition => self.reveal_transform(TransformField::Position),
            Action::ShowScale => self.reveal_transform(TransformField::Scale),
            Action::ShowRotation => self.reveal_transform(TransformField::Rotation),
            Action::ShowOpacity => self.reveal_transform(TransformField::Opacity),
            Action::ShowAnchor => self.reveal_transform(TransformField::Anchor),
            Action::ShowAnimated => {
                let Some(comp) = self.doc.comp() else { return };
                let layers: Vec<usize> = if sel.is_empty() {
                    (0..comp.layers.len()).collect()
                } else {
                    sel.clone()
                };
                let reveal = layers
                    .iter()
                    .filter_map(|&i| comp.layers.get(i))
                    .filter_map(|l| Some((l.id?, edit::animated_props(l))))
                    .collect();
                self.timeline.reveal(reveal);
            }
            Action::ShowWaveform => self.timeline.show_waveform = !self.timeline.show_waveform,
            Action::EasyEase => self.ease_selected(edit::EaseKind::Both),
            Action::EaseIn => self.ease_selected(edit::EaseKind::In),
            Action::EaseOut => self.ease_selected(edit::EaseKind::Out),
            Action::ToggleGraph => self.timeline.graph = !self.timeline.graph,
            Action::NewSolid => self.add_layer("Nouveau solide", |_, _| {
                edit::solid_layer(Color::from_srgb8(0x11, 0x11, 0x13, 255))
            }),
            Action::NewText => {
                self.add_layer("Nouveau texte", |c, _| edit::text_layer(c, "TEXTE"));
                self.focus_text = true;
            }
            Action::NewShape => self.add_layer("Nouveau calque de forme", |c, _| {
                edit::shape_layer(c, false)
            }),
            Action::NewZigzag => self.add_layer("Nouveau zigzag", edit::zigzag_layer),
            Action::NewNull => self.add_layer("Nouveau nul", |c, _| edit::null_layer(c)),
            Action::NewAdjustment => {
                self.add_layer("Nouveau calque d'effets", |_, _| edit::adjustment_layer());
                self.set_status("Calque d'effets : ajoutez-lui des effets (menu Calque › Effet)");
            }
            Action::ShowEffects => self.reveal_effects(),
            Action::SegmentLayer => match sel.first() {
                Some(&i) => segment::start(self, i),
                None => self.set_status("Sélectionnez un clip vidéo à détourer"),
            },
            Action::ToolSelect => self.tool = Tool::Select,
            Action::ToolRotate => self.tool = Tool::Rotate,
            Action::ToolAnchor => self.tool = Tool::Anchor,
            Action::ToolHand => self.tool = Tool::Hand,
            Action::ToolPen => self.tool = Tool::Pen,
            Action::ToolRoto => self.tool = Tool::Roto,
            Action::RotoPropagate => {
                if let Some(i) = self.selected_layer() {
                    segment::start_roto(self, i);
                }
            }
            Action::ToolText => self.tool = Tool::Text,
            Action::ToolShape => {
                self.tool = if self.tool == Tool::Rect {
                    Tool::Ellipse
                } else {
                    Tool::Rect
                };
            }
            Action::AddMarker => {
                self.doc.edit("Ajouter un marqueur", |c| {
                    let mut m = Marker {
                        t: None,
                        t_beats: None,
                        label: String::new(),
                    };
                    edit::set_comp_time(&mut m.t, &mut m.t_beats, t, c.tempo.as_ref());
                    c.markers.push(m);
                });
            }
            Action::Palette => self.palette = Some((String::new(), 0)),
            Action::SafeZones => self.safe_zones = !self.safe_zones,
            Action::Snapping => {
                self.snapping = !self.snapping;
                let state = if self.snapping {
                    "activé"
                } else {
                    "désactivé"
                };
                self.set_status(format!("Magnétisme {state}"));
            }
            Action::ImportFile => self.import_dialog(),
            Action::ImportAudio => self.import_audio(),
            Action::ImportSvg => self.import_svg(),
            Action::DetectTempo => {
                let msg = match self.music.as_mut().map(audio::Music::analyze) {
                    Some(true) => "Analyse du tempo…",
                    Some(false) => "Musique en cours de décodage, réessayez",
                    None => "Importez d'abord une musique (Fichier › Importer, Ctrl+I)",
                };
                self.set_status(msg);
            }
            Action::FitViewer => self.viewer.fit(),
            Action::Rename => {
                if let Some(&i) = sel.first()
                    && let Some(l) = self.doc.comp().and_then(|c| c.layers.get(i))
                {
                    self.rename = Some((i, l.name.clone()));
                }
            }
            Action::SelectAll => {
                let n = self.doc.comp().map_or(0, |c| c.layers.len());
                self.doc.selection.layers = (0..n).collect();
            }
            Action::DeselectAll => self.doc.selection.clear(),
            Action::CenterLayer => self.center_layers(),
            Action::CenterAnchor => self.center_anchor(),
            Action::FitToComp => self.fit_to_comp(),
            Action::ResetTransform => self.reset_transform(),
            Action::ToggleVisible => self.toggle_switch("Afficher / masquer", |s| &mut s.visible),
            Action::ToggleSolo => self.toggle_switch("Solo", |s| &mut s.solo),
            Action::ToggleLock => self.toggle_switch("Verrouiller", |s| &mut s.locked),
            Action::ToggleMotionBlur => {
                self.toggle_switch("Flou de mouvement", |s| &mut s.motion_blur);
            }
            Action::Toggle3D => self.toggle_switch("Calque 3D", |s| &mut s.three_d),
            Action::TimeRemap => self.toggle_time_remap(),
            Action::VelocityRamp => self.velocity_ramp(),
            Action::FrameMix => self.toggle_frame_blend(kinetik_core::FrameBlend::Mix),
            Action::PixelMotion => self.toggle_frame_blend(kinetik_core::FrameBlend::PixelMotion),
            Action::HoldKeys => self.toggle_hold(),
            Action::LinearKeys => self.linear_keys(),
            Action::SequenceBeats => self.sequence_on_beats(1.0),
            Action::SnapToBeat => self.snap_to_beat(),
            Action::WordsOnBeats => self.words = Some(learn::WordsForm::default()),
            Action::ResAuto => self.resolution = None,
            Action::ResFull => self.resolution = Some(kinetik_render::Resolution::Full),
            Action::ResHalf => self.resolution = Some(kinetik_render::Resolution::Half),
            Action::ResThird => self.resolution = Some(kinetik_render::Resolution::Third),
            Action::ResQuarter => self.resolution = Some(kinetik_render::Resolution::Quarter),
            Action::TransparencyGrid => {
                self.viewer.transparency_grid = !self.viewer.transparency_grid;
            }
            Action::ClearWorkArea => self.work_area = None,
            Action::WorkspaceDefault => self.workspace = Some(workspace::Workspace::Default),
            Action::WorkspaceAnimation => self.workspace = Some(workspace::Workspace::Animation),
            Action::WorkspaceLearn => self.workspace = Some(workspace::Workspace::Learn),
            Action::WorkspaceMinimal => self.workspace = Some(workspace::Workspace::Minimal),
            Action::WorkspaceCutting => self.workspace = Some(workspace::Workspace::Cutting),
        }
        ctx.request_repaint();
    }
}

/// Nature d'un calque, en clair.
pub(crate) fn layer_label(kind: &LayerKind) -> &'static str {
    match kind {
        LayerKind::Solid(_) => "Solide",
        LayerKind::Null => "Nul",
        LayerKind::Text(_) => "Texte",
        LayerKind::Shape(_) => "Forme",
        LayerKind::Footage(_) => "Métrage",
        LayerKind::Comp(_) => "Précomp",
        LayerKind::Adjustment => "Ajustement",
        LayerKind::Audio(_) => "Audio",
        LayerKind::Camera(_) => "Caméra",
        LayerKind::Particles(_) => "Particules",
    }
}

/// Sous-menu des préréglages de particules (calque ajouté en haut de la pile).
pub(crate) fn particles_menu(ui: &mut egui::Ui, s: &mut State) {
    ui.menu_button("Nouvelles particules", |ui| {
        let source = s
            .selected_layer()
            .and_then(|i| s.doc.comp().and_then(|c| c.layers.get(i)?.id));
        for (label, ident) in edit::PARTICLE_PRESETS {
            let needs_source = ident == "from_layer";
            if ui
                .add_enabled(!needs_source || source.is_some(), egui::Button::new(label))
                .clicked()
            {
                s.add_layer("Nouvelles particules", |c, _| {
                    edit::particle_layer(c, ident, source)
                });
                ui.close();
            }
        }
    });
}

/// Lance l'application.
pub fn run(path: Option<PathBuf>) -> eframe::Result {
    use eframe::egui_wgpu::{WgpuConfiguration, WgpuSetup, WgpuSetupCreateNew, wgpu};
    // Vello a besoin des calculs GPU (stockage en compute) : Vulkan, avec toutes les limites de
    // l'adaptateur (les défauts d'egui visent WebGL2 sur le backend GL).
    let mut setup = WgpuSetupCreateNew::without_display_handle();
    setup.instance_descriptor.backends =
        wgpu::Backends::from_env().unwrap_or(wgpu::Backends::VULKAN);
    setup.device_descriptor =
        std::sync::Arc::new(|adapter: &wgpu::Adapter| wgpu::DeviceDescriptor {
            label: Some("kinetik"),
            required_limits: adapter.limits(),
            ..Default::default()
        });
    let wgpu_options = WgpuConfiguration {
        wgpu_setup: WgpuSetup::CreateNew(setup),
        ..Default::default()
    };
    let options = eframe::NativeOptions {
        wgpu_options,
        viewport: egui::ViewportBuilder::default()
            .with_title("Kinetik")
            .with_app_id("kinetik")
            .with_inner_size([1600.0, 960.0])
            .with_min_inner_size([960.0, 600.0]),
        renderer: eframe::Renderer::Wgpu,
        ..Default::default()
    };
    eframe::run_native(
        "Kinetik",
        options,
        Box::new(move |cc| Ok(Box::new(KinetikApp::new(cc, path)))),
    )
}
