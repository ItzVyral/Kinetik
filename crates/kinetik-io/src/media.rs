//! Empreintes et relocalisation des médias (`docs/engine/format-projet.md` : « chemin
//! relatif et empreinte SHA-256 ») : un projet déplacé, ou dont les médias ont été rangés
//! ailleurs, retrouve ses fichiers.
//!
//! - Empreinte : SHA-256 du fichier entier (FIPS 180-4), calculée une fois, à l'enregistrement.
//! - Relocalisation : un média introuvable est cherché sous les dossiers donnés (4 niveaux au
//!   plus), d'abord par son nom de fichier ; un candidat n'est retenu que si son empreinte est
//!   la même (si elle est connue). Sans fichier du même nom, un média renommé est reconnu à
//!   son empreinte parmi les fichiers de même extension (300 au plus).

use kinetik_core::Project;
use std::io::Read;
use std::path::{Path, PathBuf};

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

/// SHA-256 incrémental.
#[derive(Debug, Clone)]
pub struct Sha256 {
    h: [u32; 8],
    buf: [u8; 64],
    len: usize,
    total: u64,
}

impl Default for Sha256 {
    fn default() -> Self {
        Self {
            h: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
                0x5be0cd19,
            ],
            buf: [0; 64],
            len: 0,
            total: 0,
        }
    }
}

impl Sha256 {
    fn block(&mut self, b: &[u8; 64]) {
        let mut w = [0u32; 64];
        for (i, c) in b.chunks_exact(4).enumerate() {
            w[i] = u32::from_be_bytes([c[0], c[1], c[2], c[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut bb, mut c, mut d, mut e, mut f, mut g, mut h] = self.h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & bb) ^ (a & c) ^ (bb & c);
            let t2 = s0.wrapping_add(maj);
            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = bb;
            bb = a;
            a = t1.wrapping_add(t2);
        }
        for (x, y) in self.h.iter_mut().zip([a, bb, c, d, e, f, g, h]) {
            *x = x.wrapping_add(y);
        }
    }

    pub fn update(&mut self, mut data: &[u8]) {
        self.total += data.len() as u64;
        while !data.is_empty() {
            let n = (64 - self.len).min(data.len());
            self.buf[self.len..self.len + n].copy_from_slice(&data[..n]);
            self.len += n;
            data = &data[n..];
            if self.len == 64 {
                let b = self.buf;
                self.block(&b);
                self.len = 0;
            }
        }
    }

    /// Empreinte en hexadécimal (64 caractères).
    pub fn hex(mut self) -> String {
        let bits = self.total.wrapping_mul(8);
        self.update(&[0x80]);
        while self.len != 56 {
            self.update(&[0]);
        }
        self.update(&bits.to_be_bytes());
        self.h.iter().map(|x| format!("{x:08x}")).collect()
    }
}

/// SHA-256 d'un fichier.
pub fn file_sha256(path: &Path) -> std::io::Result<String> {
    let mut f = std::fs::File::open(path)?;
    let mut h = Sha256::default();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.hex())
}

/// Chemin d'un média, résolu par rapport au dossier du projet.
pub fn resolve(asset_path: &str, dir: Option<&Path>) -> PathBuf {
    let p = Path::new(asset_path);
    match dir {
        Some(d) if p.is_relative() => d.join(p),
        _ => p.to_owned(),
    }
}

/// Calcule les empreintes manquantes des médias présents (séquences d'images exclues).
/// Renvoie le nombre d'empreintes ajoutées.
pub fn fill_hashes(project: &mut Project, dir: Option<&Path>) -> usize {
    let mut n = 0;
    for a in project.assets.values_mut() {
        if a.sha256.is_some() || a.path.contains('%') {
            continue;
        }
        if let Ok(h) = file_sha256(&resolve(&a.path, dir)) {
            a.sha256 = Some(h);
            n += 1;
        }
    }
    n
}

/// Fichiers sous `root` (4 niveaux au plus, dossiers cachés ignorés).
fn walk(root: &Path, depth: u32, out: &mut Vec<PathBuf>) {
    if depth > 4 || out.len() > 200_000 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for e in entries.flatten() {
        let p = e.path();
        if e.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        match e.file_type() {
            Ok(t) if t.is_dir() => walk(&p, depth + 1, out),
            Ok(t) if t.is_file() => out.push(p),
            _ => {}
        }
    }
}

/// Retrouve les médias introuvables sous `roots` ; renvoie `(identifiant, nouveau chemin)`
/// des médias relocalisés (chemins absolus).
pub fn relink(
    project: &mut Project,
    dir: Option<&Path>,
    roots: &[PathBuf],
) -> Vec<(String, PathBuf)> {
    let missing: Vec<String> = project
        .assets
        .iter()
        .filter(|(_, a)| !a.path.contains('%') && !resolve(&a.path, dir).exists())
        .map(|(id, _)| id.clone())
        .collect();
    if missing.is_empty() {
        return Vec::new();
    }
    let mut files = Vec::new();
    for r in roots {
        walk(r, 0, &mut files);
    }
    let mut out = Vec::new();
    for id in missing {
        let Some(a) = project.assets.get(&id) else {
            continue;
        };
        let wanted = resolve(&a.path, dir);
        let name = wanted.file_name().map(std::ffi::OsStr::to_owned);
        let ext = wanted.extension().map(std::ffi::OsStr::to_owned);
        let ok = |p: &Path| match &a.sha256 {
            Some(h) => file_sha256(p).is_ok_and(|x| &x == h),
            None => true,
        };
        let by_name = files
            .iter()
            .filter(|f| f.file_name().map(std::ffi::OsStr::to_owned) == name)
            .find(|f| ok(f));
        let found = by_name.cloned().or_else(|| {
            a.sha256.as_ref()?;
            files
                .iter()
                .filter(|f| f.extension().map(std::ffi::OsStr::to_owned) == ext)
                .take(300)
                .find(|f| ok(f))
                .cloned()
        });
        if let Some(f) = found
            && let Some(asset) = project.assets.get_mut(&id)
        {
            asset.path = f.to_string_lossy().into_owned();
            out.push((id, f));
        }
    }
    out
}

/// Dossiers où chercher les médias d'un projet : le sien, son parent, et les dossiers usuels
/// de l'utilisateur.
pub fn default_roots(dir: Option<&Path>) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Some(d) = dir {
        roots.push(d.to_owned());
        if let Some(p) = d.parent() {
            roots.push(p.to_owned());
        }
    }
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        for sub in [
            "Vidéos",
            "Videos",
            "Téléchargements",
            "Downloads",
            "Musique",
            "Music",
            "Images",
            "Pictures",
        ] {
            let p = home.join(sub);
            if p.is_dir() {
                roots.push(p);
            }
        }
    }
    roots
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests : unwrap autorisé (CLAUDE.md)")]
    use super::*;

    fn sha(s: &[u8]) -> String {
        let mut h = Sha256::default();
        h.update(s);
        h.hex()
    }

    /// Vecteurs de FIPS 180-4 (exemples du NIST).
    #[test]
    fn sha256_reference_vectors() {
        assert_eq!(
            sha(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
        // Découpage arbitraire : même empreinte.
        let mut h = Sha256::default();
        for part in [&b"ab"[..], b"c"] {
            h.update(part);
        }
        assert_eq!(h.hex(), sha(b"abc"));
    }

    #[test]
    fn moved_media_are_found_again() {
        let root = std::env::temp_dir().join(format!("kinetik-relink-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("ancien")).unwrap();
        std::fs::create_dir_all(root.join("rangé/clips")).unwrap();
        let old = root.join("ancien/plan.mp4");
        std::fs::write(&old, b"contenu du plan").unwrap();
        // Un homonyme différent : écarté par l'empreinte.
        std::fs::write(root.join("rangé/plan.mp4"), b"autre chose").unwrap();
        let mut p = Project::default();
        p.assets.insert(
            "plan".into(),
            kinetik_core::Asset {
                path: old.to_string_lossy().into_owned(),
                ..Default::default()
            },
        );
        assert_eq!(fill_hashes(&mut p, None), 1);
        // Le fichier est rangé ailleurs, puis renommé.
        let moved = root.join("rangé/clips/plan-renommé.mp4");
        std::fs::rename(&old, &moved).unwrap();
        let found = relink(&mut p, None, std::slice::from_ref(&root));
        assert_eq!(found, vec![("plan".to_owned(), moved.clone())]);
        assert_eq!(p.assets["plan"].path, moved.to_string_lossy());
        let _ = std::fs::remove_dir_all(&root);
    }
}
