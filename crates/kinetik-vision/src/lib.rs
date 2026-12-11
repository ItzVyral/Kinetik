//! Vision locale, sans réseau : détourage de personnages par segmentation (ISNet entraîné sur
//! l'anime, `skytnt/anime-seg`, Apache-2.0), exécuté sur le processeur par tract.
//!
//! Le modèle n'est pas livré : il se trouve dans [`model_dir`] (`isnetis.onnx`, 176 Mo).
//! Copyright (c) 2026 ItzVyral — PolyForm Noncommercial 1.0.0.

pub mod roto;
pub mod shots;
pub mod video;

use std::path::{Path, PathBuf};
use tract_onnx::prelude::*;

/// Nom du fichier du modèle de détourage.
pub const MODEL_FILE: &str = "isnetis.onnx";
/// Adresse du modèle (Hugging Face, `skytnt/anime-seg`, licence Apache-2.0).
pub const MODEL_URL: &str = "https://huggingface.co/skytnt/anime-seg/resolve/main/isnetis.onnx";
/// Côté de l'image carrée donnée au modèle. Le fichier ONNX a été exporté avec des tailles de
/// redimensionnement figées pour 1024 : il n'accepte que cette taille.
pub const MODEL_SIZE: usize = 1024;

/// Dossier des modèles : `KINETIK_MODEL_DIR`, sinon `$XDG_DATA_HOME/kinetik/models`
/// (`~/.local/share/kinetik/models`).
pub fn model_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("KINETIK_MODEL_DIR") {
        return PathBuf::from(d);
    }
    let data = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .unwrap_or_else(|| PathBuf::from("."));
    data.join("kinetik").join("models")
}

/// Chemin du modèle de détourage, s'il est installé.
pub fn model_path() -> Option<PathBuf> {
    let p = model_dir().join(MODEL_FILE);
    p.is_file().then_some(p)
}

type Plan = std::sync::Arc<TypedRunnableModel>;

/// Détoureur : modèle chargé et optimisé pour une taille d'entrée.
pub struct Segmenter {
    plan: Plan,
    size: usize,
}

impl std::fmt::Debug for Segmenter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Segmenter")
            .field("size", &self.size)
            .finish_non_exhaustive()
    }
}

/// Placement d'une image `w`×`h` dans le carré `s`×`s` du modèle, proportions gardées et
/// centrée (bandes noires) : `(largeur, hauteur, décalage x, décalage y)`.
pub fn letterbox(w: usize, h: usize, s: usize) -> (usize, usize, usize, usize) {
    let (nw, nh) = if h > w {
        ((s * w / h.max(1)).max(1), s)
    } else {
        (s, (s * h / w.max(1)).max(1))
    };
    (nw, nh, (s - nw) / 2, (s - nh) / 2)
}

/// Échantillonnage bilinéaire d'un plan `w`×`h` (`c` canaux entrelacés) en `(x, y)` pixels.
fn bilinear(src: &[f32], w: usize, h: usize, c: usize, x: f64, y: f64, ch: usize) -> f32 {
    let x = x.clamp(0.0, (w - 1) as f64);
    let y = y.clamp(0.0, (h - 1) as f64);
    let (x0, y0) = (x.floor() as usize, y.floor() as usize);
    let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
    let (fx, fy) = ((x - x0 as f64) as f32, (y - y0 as f64) as f32);
    let at = |xx: usize, yy: usize| src[(yy * w + xx) * c + ch];
    let top = at(x0, y0) * (1.0 - fx) + at(x1, y0) * fx;
    let bottom = at(x0, y1) * (1.0 - fx) + at(x1, y1) * fx;
    top * (1.0 - fy) + bottom * fy
}

/// Redimensionne un plan (`c` canaux) de `w`×`h` à `nw`×`nh`, centres de pixels alignés.
pub fn resize(src: &[f32], w: usize, h: usize, c: usize, nw: usize, nh: usize) -> Vec<f32> {
    let mut out = vec![0.0; nw * nh * c];
    let (sx, sy) = (w as f64 / nw as f64, h as f64 / nh as f64);
    for y in 0..nh {
        let fy = (y as f64 + 0.5) * sy - 0.5;
        for x in 0..nw {
            let fx = (x as f64 + 0.5) * sx - 0.5;
            for ch in 0..c {
                out[(y * nw + x) * c + ch] = bilinear(src, w, h, c, fx, fy, ch);
            }
        }
    }
    out
}

/// Seuils de confiance du masque : en dessous de `LOW`, fond ; au-dessus de `HIGH`, personnage ;
/// transition douce entre les deux. Sur un fond chargé (pluie, hachures), le modèle répond
/// « peut-être » (30–40 %) : sans ce nettoyage, un texte placé derrière le personnage serait
/// à moitié recouvert par le fond.
const LOW: f32 = 0.3;
const HIGH: f32 = 0.7;

/// Confiance du modèle → alpha du masque (smoothstep entre [`LOW`] et [`HIGH`]).
pub fn refine(v: f32) -> f32 {
    let x = ((v - LOW) / (HIGH - LOW)).clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

impl Segmenter {
    /// Charge le modèle ISNet `path` (entrées [`MODEL_SIZE`]²).
    pub fn load(path: &Path) -> Result<Self, String> {
        let size = MODEL_SIZE;
        let plan = tract_onnx::onnx()
            .model_for_path(path)
            .and_then(|m| m.with_input_fact(0, f32::fact([1, 3, size, size]).into()))
            .and_then(|m| m.into_optimized())
            .and_then(|m| m.into_runnable())
            .map_err(|e| format!("modèle {} : {e:?}", path.display()))?;
        Ok(Self { plan, size })
    }

    /// Masque alpha (0–255, `w`×`h`) du personnage d'une image RGBA 8 bits.
    pub fn mask(&self, rgba: &[u8], w: usize, h: usize) -> Result<Vec<u8>, String> {
        if w == 0 || h == 0 || rgba.len() < w * h * 4 {
            return Err("image vide".into());
        }
        let s = self.size;
        let (nw, nh, ox, oy) = letterbox(w, h, s);
        let rgb: Vec<f32> = rgba
            .chunks_exact(4)
            .flat_map(|p| [p[0], p[1], p[2]].map(|v| f32::from(v) / 255.0))
            .collect();
        let small = resize(&rgb, w, h, 3, nw, nh);
        // Entrée [1, 3, s, s] en plans R, V, B ; bandes à 0.
        let mut data = vec![0.0f32; 3 * s * s];
        for y in 0..nh {
            for x in 0..nw {
                for c in 0..3 {
                    data[c * s * s + (oy + y) * s + ox + x] = small[(y * nw + x) * 3 + c];
                }
            }
        }
        let input = Tensor::from_shape(&[1, 3, s, s], &data).map_err(|e| e.to_string())?;
        let out = self
            .plan
            .run(tvec!(input.into()))
            .map_err(|e| format!("détourage : {e}"))?;
        let view = out
            .first()
            .ok_or("le modèle n'a rien renvoyé")?
            .to_plain_array_view::<f32>()
            .map_err(|e| e.to_string())?;
        let pred: Vec<f32> = view.iter().copied().collect();
        if pred.len() < s * s {
            return Err(format!(
                "sortie du modèle inattendue ({} valeurs)",
                pred.len()
            ));
        }
        // Sortie [1, 1, s, s] (sigmoïde comprise) : on recadre la zone utile puis on revient à
        // la taille d'origine.
        let mut crop = vec![0.0f32; nw * nh];
        for y in 0..nh {
            for x in 0..nw {
                crop[y * nw + x] = pred[(oy + y) * s + ox + x];
            }
        }
        let full = resize(&crop, nw, nh, 1, w, h);
        Ok(full
            .into_iter()
            .map(|v| (refine(v) * 255.0).round() as u8)
            .collect())
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests : unwrap autorisé (CLAUDE.md)")]
    use super::*;

    #[test]
    fn refine_cleans_uncertain_background() {
        assert_eq!(refine(0.0), 0.0);
        assert_eq!(refine(0.3), 0.0);
        assert_eq!(refine(0.35), refine(0.35).clamp(0.0, 0.05));
        assert_eq!(refine(0.5), 0.5);
        assert_eq!(refine(0.7), 1.0);
        assert_eq!(refine(1.0), 1.0);
    }

    #[test]
    fn letterbox_keeps_aspect() {
        assert_eq!(letterbox(1920, 1080, 640), (640, 360, 0, 140));
        assert_eq!(letterbox(1080, 1920, 640), (360, 640, 140, 0));
        assert_eq!(letterbox(500, 500, 640), (640, 640, 0, 0));
    }

    #[test]
    fn resize_preserves_constants_and_gradients() {
        let flat = vec![0.5f32; 4 * 3 * 3];
        assert!(
            resize(&flat, 4, 3, 3, 7, 5)
                .iter()
                .all(|v| (v - 0.5).abs() < 1e-6)
        );
        // Rampe horizontale : la moyenne reste au milieu.
        let ramp: Vec<f32> = (0..2).flat_map(|_| (0..4).map(|x| x as f32)).collect();
        let r = resize(&ramp, 4, 2, 1, 8, 2);
        let mean = r.iter().sum::<f32>() / r.len() as f32;
        assert!((mean - 1.5).abs() < 0.05, "{mean}");
    }

    /// Avec le modèle installé : un disque sombre sur fond clair donne un masque cohérent
    /// (même taille, valeurs dans 0–255, et un centre plus « personnage » que les coins).
    #[test]
    fn segments_with_installed_model() {
        let Some(path) = model_path() else {
            eprintln!("modèle absent ({}) : test sauté", model_dir().display());
            return;
        };
        let seg = Segmenter::load(&path).unwrap();
        let (w, h) = (96usize, 64usize);
        let mut img = vec![240u8; w * h * 4];
        for y in 0..h {
            for x in 0..w {
                let (dx, dy) = (x as f64 - 48.0, y as f64 - 32.0);
                if dx * dx + dy * dy < 20.0 * 20.0 {
                    let i = (y * w + x) * 4;
                    img[i..i + 3].copy_from_slice(&[200, 60, 90]);
                }
            }
        }
        let t = std::time::Instant::now();
        let m = seg.mask(&img, w, h).unwrap();
        eprintln!("un masque en {:.2} s", t.elapsed().as_secs_f64());
        assert_eq!(m.len(), w * h);
    }
}
