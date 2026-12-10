//! Cache d'images du viewer : chaque image rendue reste dans une texture GPU (affichée telle
//! quelle par egui) tant que le projet ne change pas. Lecture en boucle sans re-rendu.

use eframe::egui;
use eframe::egui_wgpu;
use kinetik_core::Project;
use kinetik_render::{Renderer, wgpu};
use std::collections::HashMap;
use std::sync::Arc;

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

struct Slot {
    _texture: wgpu::Texture,
    view: wgpu::TextureView,
    id: egui::TextureId,
    frame: Option<i64>,
    last_use: u64,
}

/// Ce qui invalide le cache : révision du document, composition, taille, aperçu de preset.
#[derive(Debug, Clone, PartialEq)]
pub struct CacheKey {
    pub revision: u64,
    pub comp: String,
    pub size: (u32, u32),
    pub preview: u64,
}

/// Cache d'images rendues, à budget mémoire fixe (LRU).
pub struct FrameCache {
    key: Option<CacheKey>,
    slots: Vec<Slot>,
    by_frame: HashMap<i64, usize>,
    budget_bytes: u64,
    tick: u64,
    /// Nombre de rendus effectués (hors cache).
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

    /// Nombre d'images en cache (barre verte de la timeline, comme AE).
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

    /// Invalide si la clé change (le contenu des textures est gardé si la taille est la même :
    /// elles sont réutilisées).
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

    fn new_slot(gpu: &Gpu, (w, h): (u32, u32)) -> Slot {
        let texture = gpu.device.create_texture(&wgpu::TextureDescriptor {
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
            usage: wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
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
        let (w, h) = key.size;
        let per_frame = u64::from(w) * u64::from(h) * 4;
        let max_slots = (self.budget_bytes / per_frame.max(1)).max(2) as usize;
        let i = if self.slots.len() < max_slots {
            self.slots.push(Self::new_slot(gpu, key.size));
            self.slots.len() - 1
        } else {
            // Moins récemment utilisée.
            let i = (0..self.slots.len())
                .min_by_key(|&i| self.slots[i].last_use)
                .unwrap_or(0);
            if let Some(old) = self.slots[i].frame.take() {
                self.by_frame.remove(&old);
            }
            i
        };
        renderer
            .render_to_view(project, &key.comp, t, &self.slots[i].view)
            .map_err(|e| e.to_string())?;
        self.renders += 1;
        let slot = &mut self.slots[i];
        slot.frame = Some(frame);
        slot.last_use = self.tick;
        self.by_frame.insert(frame, i);
        Ok(slot.id)
    }
}
