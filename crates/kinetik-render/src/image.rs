//! Image RGBA 8 bits sRGB (alpha **non** prémultiplié) et comparaisons (SSIM) pour les golden
//! tests et la comparaison à la vidéo de référence (phase 6).

/// Image RGBA8, sRGB, alpha droit, lignes contiguës de haut en bas.
#[derive(Clone, PartialEq, Eq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

impl std::fmt::Debug for Image {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Image({}×{})", self.width, self.height)
    }
}

impl Image {
    /// Image transparente.
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            pixels: vec![0; width as usize * height as usize * 4],
        }
    }

    /// Pixel `(x, y)` en RGBA ; `None` hors image.
    pub fn pixel(&self, x: u32, y: u32) -> Option<[u8; 4]> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let i = (y as usize * self.width as usize + x as usize) * 4;
        self.pixels.get(i..i + 4).and_then(|p| p.try_into().ok())
    }

    fn luma(&self) -> Vec<f64> {
        self.pixels
            .chunks_exact(4)
            .map(|p| {
                // Luma Rec. 601 sur les valeurs sRGB, composée sur blanc selon l'alpha.
                let a = f64::from(p[3]) / 255.0;
                let c = |v: u8| f64::from(v) * a + 255.0 * (1.0 - a);
                0.299 * c(p[0]) + 0.587 * c(p[1]) + 0.114 * c(p[2])
            })
            .collect()
    }
}

impl Image {
    /// Réduction par moyenne de blocs `k`×`k` (alpha prémultiplié pendant la moyenne) : sert à
    /// comparer un rendu en résolution réduite au rendu plein (tests). Les bords incomplets sont
    /// moyennés sur les pixels présents.
    pub fn box_downsample(&self, k: u32) -> Image {
        let k = k.max(1);
        let (w, h) = (self.width.div_ceil(k), self.height.div_ceil(k));
        let mut out = Image::new(w, h);
        for y in 0..h {
            for x in 0..w {
                let mut acc = [0.0f64; 4];
                let mut n = 0.0;
                for yy in y * k..((y + 1) * k).min(self.height) {
                    for xx in x * k..((x + 1) * k).min(self.width) {
                        let i = (yy * self.width + xx) as usize * 4;
                        let a = f64::from(self.pixels[i + 3]);
                        for c in 0..3 {
                            acc[c] += f64::from(self.pixels[i + c]) * a;
                        }
                        acc[3] += a;
                        n += 1.0;
                    }
                }
                let o = (y * w + x) as usize * 4;
                if acc[3] > 0.0 {
                    for c in 0..3 {
                        out.pixels[o + c] = (acc[c] / acc[3]).round() as u8;
                    }
                }
                out.pixels[o + 3] = (acc[3] / n).round() as u8;
            }
        }
        out
    }
}

/// Résolution de rendu (menu « Résolution » du viewer et des réglages de rendu d'AE,
/// `08-interface-et-raccourcis.md` §1) : un pixel rendu pour 1, 2, 3 ou 4 pixels de comp.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Resolution {
    #[default]
    Full,
    Half,
    Third,
    Quarter,
}

impl Resolution {
    pub const ALL: [Resolution; 4] = [
        Resolution::Full,
        Resolution::Half,
        Resolution::Third,
        Resolution::Quarter,
    ];

    /// Pixels de comp par pixel rendu (1 à 4).
    pub fn divisor(self) -> u32 {
        match self {
            Resolution::Full => 1,
            Resolution::Half => 2,
            Resolution::Third => 3,
            Resolution::Quarter => 4,
        }
    }

    /// Échelle de rendu (1, 1/2, 1/3, 1/4).
    pub fn scale(self) -> f64 {
        1.0 / f64::from(self.divisor())
    }

    /// Libellé d'AE en français.
    pub fn label(self) -> &'static str {
        match self {
            Resolution::Full => "Intégrale",
            Resolution::Half => "Demie",
            Resolution::Third => "Tiers",
            Resolution::Quarter => "Quart",
        }
    }

    /// `full`, `half`, `third`, `quarter` (ou 1, 2, 3, 4).
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_lowercase().as_str() {
            "full" | "1" | "integrale" | "intégrale" => Some(Resolution::Full),
            "half" | "2" | "demie" => Some(Resolution::Half),
            "third" | "3" | "tiers" => Some(Resolution::Third),
            "quarter" | "4" | "quart" => Some(Resolution::Quarter),
            _ => None,
        }
    }
}

/// Écart maximal entre deux images de même taille, par composante (0–255). `None` si les tailles
/// diffèrent.
pub fn max_abs_diff(a: &Image, b: &Image) -> Option<u8> {
    if (a.width, a.height) != (b.width, b.height) {
        return None;
    }
    Some(
        a.pixels
            .iter()
            .zip(&b.pixels)
            .map(|(x, y)| x.abs_diff(*y))
            .max()
            .unwrap_or(0),
    )
}

/// SSIM moyen (Wang et al. 2004) sur la luma, fenêtres 8×8 au pas de 4. 1 = identique.
/// `None` si les tailles diffèrent ou si l'image est plus petite qu'une fenêtre.
pub fn ssim(a: &Image, b: &Image) -> Option<f64> {
    const WIN: usize = 8;
    const STEP: usize = 4;
    const C1: f64 = (0.01 * 255.0) * (0.01 * 255.0);
    const C2: f64 = (0.03 * 255.0) * (0.03 * 255.0);
    if (a.width, a.height) != (b.width, b.height) {
        return None;
    }
    let (w, h) = (a.width as usize, a.height as usize);
    if w < WIN || h < WIN {
        return None;
    }
    let (la, lb) = (a.luma(), b.luma());
    let (mut total, mut count) = (0.0, 0usize);
    let n = (WIN * WIN) as f64;
    for y in (0..=h - WIN).step_by(STEP) {
        for x in (0..=w - WIN).step_by(STEP) {
            let (mut sa, mut sb, mut saa, mut sbb, mut sab) = (0.0, 0.0, 0.0, 0.0, 0.0);
            for j in 0..WIN {
                for i in 0..WIN {
                    let k = (y + j) * w + x + i;
                    let (pa, pb) = (la[k], lb[k]);
                    sa += pa;
                    sb += pb;
                    saa += pa * pa;
                    sbb += pb * pb;
                    sab += pa * pb;
                }
            }
            let (ma, mb) = (sa / n, sb / n);
            let va = saa / n - ma * ma;
            let vb = sbb / n - mb * mb;
            let cov = sab / n - ma * mb;
            total += ((2.0 * ma * mb + C1) * (2.0 * cov + C2))
                / ((ma * ma + mb * mb + C1) * (va + vb + C2));
            count += 1;
        }
    }
    Some(total / count as f64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn box_downsample_averages_premultiplied() {
        let mut img = Image::new(3, 2);
        // Pixel opaque rouge + pixel transparent : la couleur reste rouge, alpha moitié.
        img.pixels[0..4].copy_from_slice(&[255, 0, 0, 255]);
        img.pixels[4..8].copy_from_slice(&[0, 255, 0, 0]);
        let d = img.box_downsample(2);
        assert_eq!((d.width, d.height), (2, 1));
        assert_eq!(d.pixel(0, 0), Some([255, 0, 0, 64]));
        assert_eq!(d.pixel(1, 0), Some([0, 0, 0, 0]));
        assert_eq!(Resolution::parse("Half"), Some(Resolution::Half));
        assert_eq!(Resolution::Third.divisor(), 3);
    }

    fn solid(w: u32, h: u32, c: [u8; 4]) -> Image {
        Image {
            width: w,
            height: h,
            pixels: c
                .iter()
                .copied()
                .cycle()
                .take((w * h * 4) as usize)
                .collect(),
        }
    }

    #[test]
    fn pixel_access() {
        let img = solid(3, 2, [1, 2, 3, 4]);
        assert_eq!(img.pixel(2, 1), Some([1, 2, 3, 4]));
        assert_eq!(img.pixel(3, 0), None);
        assert_eq!(format!("{:?}", Image::new(4, 5)), "Image(4×5)");
    }

    #[test]
    fn identical_images_have_ssim_one() {
        let mut img = solid(32, 32, [200, 10, 10, 255]);
        for (i, p) in img.pixels.iter_mut().enumerate() {
            *p = p.wrapping_add((i % 7) as u8 * 20);
        }
        assert!((ssim(&img, &img).unwrap() - 1.0).abs() < 1e-12);
        assert_eq!(max_abs_diff(&img, &img), Some(0));
    }

    #[test]
    fn different_images_have_lower_ssim() {
        let a = solid(32, 32, [0, 0, 0, 255]);
        let mut b = a.clone();
        for y in 0..16u32 {
            for x in 0..32u32 {
                let i = ((y * 32 + x) * 4) as usize;
                b.pixels[i..i + 3].copy_from_slice(&[255, 255, 255]);
            }
        }
        let s = ssim(&a, &b).unwrap();
        assert!(s < 0.6, "{s}");
        assert_eq!(max_abs_diff(&a, &b), Some(255));
        assert_eq!(ssim(&a, &solid(16, 16, [0; 4])), None);
        assert_eq!(ssim(&solid(4, 4, [0; 4]), &solid(4, 4, [0; 4])), None);
    }
}
