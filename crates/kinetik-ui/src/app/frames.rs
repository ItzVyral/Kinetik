//! Cache d'images du viewer : chaque image rendue reste dans une texture GPU (affichée telle
//! quelle par egui) tant que le projet ne change pas. Lecture en boucle sans re-rendu.
//!
//! Pré-rendu (RAM preview d'AE) : pendant la lecture, des fils de rendu jumeaux (un par cœur,
//! même GPU) rendent les images à venir dans leurs propres textures, reprises par le cache.

use eframe::egui;
use eframe::egui_wgpu;
use kinetik_core::Project;
use kinetik_render::{Renderer, wgpu};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};

/// Accès au GPU d'eframe.
pub struct Gpu {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pub egui: Arc<egui::mutex::RwLock<egui_wgpu::Renderer>>,
}

impl std::fmt::Debug for Gpu {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Gpu").finish_non_exhaustive()
    }
}

/// Texture d'image du viewer (`Rgba8Unorm`, écrite par Vello, lue par egui).
fn new_texture(device: &wgpu::Device, (w, h): (u32, u32)) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("kinetik-viewer"),
        size: wgpu::Extent3d {
            width: w.max(1),
            height: h.max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::STORAGE_BINDING
            | wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    })
}

/// Texture remplie avec l'image `img` (cache disque).
fn upload(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    img: &kinetik_render::Image,
) -> wgpu::Texture {
    let texture = new_texture(device, (img.width, img.height));
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &img.pixels,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(4 * img.width),
            rows_per_image: Some(img.height),
        },
        wgpu::Extent3d {
            width: img.width,
            height: img.height,
            depth_or_array_layers: 1,
        },
    );
    texture
}

struct Slot {
    _texture: wgpu::Texture,
    view: wgpu::TextureView,
    id: egui::TextureId,
    frame: Option<i64>,
    last_use: u64,
}

/// Ce qui invalide le cache : révision du document, composition, taille rendue (résolution
/// comprise), aperçu de preset.
#[derive(Debug, Clone, PartialEq)]
pub struct CacheKey {
    pub revision: u64,
    pub comp: String,
    /// Taille de l'image rendue (taille de la comp × résolution).
    pub size: (u32, u32),
    /// Échelle de rendu (1, 1/2, 1/3, 1/4).
    pub scale: f64,
    pub preview: u64,
}

/// Cache d'images rendues, à budget mémoire fixe (LRU).
pub struct FrameCache {
    key: Option<CacheKey>,
    slots: Vec<Slot>,
    by_frame: HashMap<i64, usize>,
    budget_bytes: u64,
    tick: u64,
    /// Nombre de rendus effectués (hors cache) sur le fil de l'interface.
    pub renders: u64,
}

impl std::fmt::Debug for FrameCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FrameCache")
            .field("cached", &self.by_frame.len())
            .finish_non_exhaustive()
    }
}

impl FrameCache {
    pub fn new(budget_bytes: u64) -> Self {
        Self {
            key: None,
            slots: Vec::new(),
            by_frame: HashMap::new(),
            budget_bytes,
            tick: 0,
            renders: 0,
        }
    }

    /// Images en cache (barre verte de la timeline, comme AE).
    pub fn cached_frames(&self) -> impl Iterator<Item = i64> + '_ {
        self.by_frame.keys().copied()
    }

    fn free_all(&mut self, gpu: &Gpu) {
        let mut egui = gpu.egui.write();
        for s in self.slots.drain(..) {
            egui.free_texture(&s.id);
        }
        self.by_frame.clear();
    }

    /// Invalide si la clé change (les textures sont gardées et réutilisées si la taille est la
    /// même).
    fn check_key(&mut self, gpu: &Gpu, key: &CacheKey) {
        if self.key.as_ref() == Some(key) {
            return;
        }
        if self.key.as_ref().is_none_or(|k| k.size != key.size) {
            self.free_all(gpu);
        }
        self.by_frame.clear();
        for s in &mut self.slots {
            s.frame = None;
        }
        self.key = Some(key.clone());
    }

    fn slot_from(gpu: &Gpu, texture: wgpu::Texture) -> Slot {
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let id =
            gpu.egui
                .write()
                .register_native_texture(&gpu.device, &view, wgpu::FilterMode::Linear);
        Slot {
            _texture: texture,
            view,
            id,
            frame: None,
            last_use: 0,
        }
    }

    fn max_slots(&self, (w, h): (u32, u32)) -> usize {
        let per_frame = u64::from(w) * u64::from(h) * 4;
        (self.budget_bytes / per_frame.max(1)).max(2) as usize
    }

    /// Emplacement libre, ou celui de l'image la moins récemment utilisée.
    fn free_slot(&mut self, gpu: &Gpu, size: (u32, u32)) -> usize {
        if self.slots.len() < self.max_slots(size) {
            self.slots
                .push(Self::slot_from(gpu, new_texture(&gpu.device, size)));
            return self.slots.len() - 1;
        }
        let i = (0..self.slots.len())
            .min_by_key(|&i| self.slots[i].last_use)
            .unwrap_or(0);
        if let Some(old) = self.slots[i].frame.take() {
            self.by_frame.remove(&old);
        }
        i
    }

    /// L'image est-elle en cache pour `key` ?
    pub fn contains(&self, key: &CacheKey, frame: i64) -> bool {
        self.key.as_ref() == Some(key) && self.by_frame.contains_key(&frame)
    }

    /// Texture de l'image `frame` (temps `t`) : en cache, ou rendue maintenant.
    pub fn frame(
        &mut self,
        gpu: &Gpu,
        renderer: &mut Renderer,
        project: &Project,
        key: &CacheKey,
        frame: i64,
        t: f64,
    ) -> Result<egui::TextureId, String> {
        self.check_key(gpu, key);
        self.tick += 1;
        if let Some(&i) = self.by_frame.get(&frame) {
            self.slots[i].last_use = self.tick;
            return Ok(self.slots[i].id);
        }
        let i = self.free_slot(gpu, key.size);
        renderer
            .render_to_view_scaled(project, &key.comp, t, key.scale, &self.slots[i].view)
            .map_err(|e| e.to_string())?;
        self.renders += 1;
        let slot = &mut self.slots[i];
        slot.frame = Some(frame);
        slot.last_use = self.tick;
        self.by_frame.insert(frame, i);
        Ok(slot.id)
    }

    /// Reprend une image rendue par un fil de pré-rendu (ignorée si la clé a changé ou si
    /// l'image est déjà là). L'image la moins récemment utilisée cède sa place si besoin.
    pub fn insert(&mut self, gpu: &Gpu, key: &CacheKey, frame: i64, texture: wgpu::Texture) {
        if self.key.as_ref() != Some(key) || self.by_frame.contains_key(&frame) {
            return;
        }
        let mut slot = Self::slot_from(gpu, texture);
        // Plus ancienne que l'image affichée : une image pré-rendue ne chasse pas les récentes.
        slot.last_use = self.tick.saturating_sub(1);
        slot.frame = Some(frame);
        let i = if self.slots.len() < self.max_slots(key.size) {
            self.slots.push(slot);
            self.slots.len() - 1
        } else {
            let i = (0..self.slots.len())
                .min_by_key(|&i| self.slots[i].last_use)
                .unwrap_or(0);
            let old = std::mem::replace(&mut self.slots[i], slot);
            if let Some(f) = old.frame {
                self.by_frame.remove(&f);
            }
            gpu.egui.write().free_texture(&old.id);
            i
        };
        self.by_frame.insert(frame, i);
    }

    /// Image en cache la plus proche avant `frame` : affichée pendant la lecture quand le
    /// pré-rendu a du retard, plutôt que de bloquer l'interface (l'audio fait foi).
    pub fn nearest_before(&mut self, key: &CacheKey, frame: i64) -> Option<egui::TextureId> {
        if self.key.as_ref() != Some(key) {
            return None;
        }
        let i = self
            .by_frame
            .iter()
            .filter(|&(&f, _)| f <= frame)
            .max_by_key(|&(&f, _)| f)
            .map(|(_, &i)| i)?;
        self.tick += 1;
        self.slots[i].last_use = self.tick;
        Some(self.slots[i].id)
    }
}

/// Image à pré-rendre.
struct Job {
    generation: u64,
    project: Arc<Project>,
    comp: String,
    frame: i64,
    t: f64,
    scale: f64,
    size: (u32, u32),
    /// Clé du cache disque (empreinte du projet connue).
    disk_key: Option<String>,
}

/// Image pré-rendue (ou erreur).
struct Done {
    generation: u64,
    frame: i64,
    texture: Result<wgpu::Texture, String>,
}

/// Fils de pré-rendu : chacun a son [`Renderer`] jumeau et rend dans ses propres textures.
pub struct Prefetch {
    jobs: Option<mpsc::Sender<Job>>,
    results: mpsc::Receiver<Done>,
    /// Génération courante (une par clé de cache) : les travaux périmés sont sautés.
    generation: Arc<AtomicU64>,
    key: Option<CacheKey>,
    in_flight: HashSet<i64>,
    workers: usize,
    threads: Vec<std::thread::JoinHandle<()>>,
}

impl std::fmt::Debug for Prefetch {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Prefetch")
            .field("workers", &self.workers)
            .field("in_flight", &self.in_flight.len())
            .finish_non_exhaustive()
    }
}

impl Prefetch {
    /// `workers` fils jumeaux de `renderer` (aucun si un jumeau ne peut pas être créé).
    pub fn new(
        renderer: &Renderer,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        workers: usize,
    ) -> Self {
        // Cache disque partagé par les fils (phase 20) : une image déjà rendue lors d'une
        // session précédente est relue au lieu d'être recalculée.
        let disk = kinetik_render::cache::FrameCache::open_default().map(Arc::new);
        let (job_tx, job_rx) = mpsc::channel::<Job>();
        let (done_tx, results) = mpsc::channel::<Done>();
        let job_rx = Arc::new(Mutex::new(job_rx));
        let generation = Arc::new(AtomicU64::new(0));
        let mut threads = Vec::new();
        for n in 0..workers {
            let Ok(mut twin) = renderer.fork() else { break };
            let (job_rx, done_tx) = (Arc::clone(&job_rx), done_tx.clone());
            let (generation, device) = (Arc::clone(&generation), device.clone());
            let (queue, disk) = (queue.clone(), disk.clone());
            let spawned = std::thread::Builder::new()
                .name(format!("kinetik-prerendu-{n}"))
                .spawn(move || {
                    loop {
                        let job = match job_rx.lock() {
                            Ok(rx) => rx.recv(),
                            Err(_) => break,
                        };
                        let Ok(job) = job else { break };
                        // Périmé (le projet a changé depuis la demande) : sauté.
                        let fresh = job.generation == generation.load(Ordering::Relaxed);
                        let texture = if let (true, Some(disk), Some(k)) =
                            (fresh, disk.as_ref(), job.disk_key.as_ref())
                        {
                            let img = match disk.get(k) {
                                Some(img) => Ok(img),
                                None => twin
                                    .render_scaled(&job.project, &job.comp, job.t, job.scale)
                                    .inspect(|img| disk.put(k, img)),
                            };
                            img.map(|img| upload(&device, &queue, &img))
                                .map_err(|e| e.to_string())
                        } else if fresh {
                            let texture = new_texture(&device, job.size);
                            let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
                            twin.render_to_view_scaled(
                                &job.project,
                                &job.comp,
                                job.t,
                                job.scale,
                                &view,
                            )
                            .map(|()| texture)
                            .map_err(|e| e.to_string())
                        } else {
                            Err(String::new())
                        };
                        let done = Done {
                            generation: job.generation,
                            frame: job.frame,
                            texture,
                        };
                        if done_tx.send(done).is_err() {
                            break;
                        }
                    }
                });
            if let Ok(t) = spawned {
                threads.push(t);
            }
        }
        Self {
            jobs: Some(job_tx),
            results,
            generation,
            key: None,
            workers: threads.len(),
            threads,
            in_flight: HashSet::new(),
        }
    }

    /// Nombre de fils actifs.
    pub fn workers(&self) -> usize {
        self.workers
    }

    /// Change de clé : les travaux en cours deviennent périmés.
    fn set_key(&mut self, key: &CacheKey) {
        if self.key.as_ref() != Some(key) {
            self.key = Some(key.clone());
            self.generation.fetch_add(1, Ordering::Relaxed);
            self.in_flight.clear();
        }
    }

    pub fn is_in_flight(&self, frame: i64) -> bool {
        self.in_flight.contains(&frame)
    }

    /// Demande les images `frames` (dans l'ordre) non encore en cache ni en cours, sans dépasser
    /// deux images en cours par fil.
    pub fn request(
        &mut self,
        cache: &FrameCache,
        key: &CacheKey,
        project: &Arc<Project>,
        project_hash: Option<u64>,
        frames: impl IntoIterator<Item = (i64, f64)>,
    ) {
        self.set_key(key);
        let Some(jobs) = &self.jobs else { return };
        let generation = self.generation.load(Ordering::Relaxed);
        for (frame, t) in frames {
            if self.in_flight.len() >= self.workers * 2 {
                break;
            }
            if self.in_flight.contains(&frame) || cache.contains(key, frame) {
                continue;
            }
            let job = Job {
                generation,
                project: Arc::clone(project),
                comp: key.comp.clone(),
                frame,
                t,
                scale: key.scale,
                size: key.size,
                disk_key: project_hash
                    .filter(|_| key.preview == 0)
                    .map(|h| kinetik_render::cache::frame_key(h, &key.comp, t, key.scale)),
            };
            if jobs.send(job).is_ok() {
                self.in_flight.insert(frame);
            }
        }
    }

    /// Reprend les images terminées dans le cache. Renvoie le nombre d'images reçues.
    pub fn collect(&mut self, gpu: &Gpu, cache: &mut FrameCache) -> usize {
        let generation = self.generation.load(Ordering::Relaxed);
        let mut n = 0;
        while let Ok(done) = self.results.try_recv() {
            if done.generation != generation {
                continue;
            }
            self.in_flight.remove(&done.frame);
            if let (Ok(texture), Some(key)) = (done.texture, &self.key) {
                cache.insert(gpu, key, done.frame, texture);
                n += 1;
            }
        }
        n
    }
}

impl Drop for Prefetch {
    fn drop(&mut self) {
        // Fermer la file arrête les fils après leur image en cours.
        self.jobs = None;
        self.generation.fetch_add(1, Ordering::Relaxed);
        for t in self.threads.drain(..) {
            let _ = t.join();
        }
    }
}
