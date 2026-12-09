//! Liste d'éditions MP4 (`elst`) de la piste audio : symphonia 0.6 la lit sans l'appliquer, si
//! bien que l'amorçage de l'encodeur AAC (1024 échantillons, ~21 ms) décalerait tout fichier
//! .m4a/.mp4. On la relit ici pour la corriger après décodage.

/// Correction à appliquer au début de l'audio décodé.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct EditCorrection {
    /// Silence à insérer au début (s) : éditions vides.
    pub leading_silence: f64,
    /// Durée à retirer au début (s) : `media_time` de la première édition non vide.
    pub skip: f64,
}

fn be_u32(b: &[u8], at: usize) -> Option<u32> {
    b.get(at..at + 4)
        .map(|s| u32::from_be_bytes([s[0], s[1], s[2], s[3]]))
}

fn be_u64(b: &[u8], at: usize) -> Option<u64> {
    b.get(at..at + 8)
        .map(|s| u64::from_be_bytes([s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7]]))
}

/// Boîtes filles `(type, contenu)` d'un contenu de boîte.
fn boxes(data: &[u8]) -> Vec<([u8; 4], &[u8])> {
    let mut out = Vec::new();
    let mut at = 0usize;
    while let Some(size) = be_u32(data, at) {
        let Some(kind) = data.get(at + 4..at + 8) else {
            break;
        };
        let (header, size) = match size {
            1 => (16usize, be_u64(data, at + 8).map_or(0, |s| s as usize)),
            0 => (8, data.len() - at),
            s => (8, s as usize),
        };
        if size < header || at + size > data.len() {
            break;
        }
        out.push((
            [kind[0], kind[1], kind[2], kind[3]],
            &data[at + header..at + size],
        ));
        at += size;
    }
    out
}

fn child<'a>(data: &'a [u8], kind: &[u8; 4]) -> Option<&'a [u8]> {
    boxes(data)
        .into_iter()
        .find(|(k, _)| k == kind)
        .map(|(_, c)| c)
}

/// Échelle de temps d'un `mvhd` ou `mdhd` (version 0 ou 1).
fn timescale(full_box: &[u8]) -> Option<u32> {
    match full_box.first()? {
        1 => be_u32(full_box, 20),
        _ => be_u32(full_box, 12),
    }
}

/// Correction de la première piste son d'un fichier MP4 (`None` : pas de MP4 ou pas d'édition).
pub fn audio_edit(file: &[u8]) -> Option<EditCorrection> {
    let moov = child(file, b"moov")?;
    let movie_scale = f64::from(timescale(child(moov, b"mvhd")?)?.max(1));
    for (kind, trak) in boxes(moov) {
        if &kind != b"trak" {
            continue;
        }
        let Some(mdia) = child(trak, b"mdia") else {
            continue;
        };
        // hdlr : version/flags (4), pre_defined (4), handler_type (4).
        if child(mdia, b"hdlr").and_then(|h| h.get(8..12)) != Some(b"soun") {
            continue;
        }
        let media_scale = f64::from(child(mdia, b"mdhd").and_then(timescale)?.max(1));
        let elst = child(child(trak, b"edts")?, b"elst")?;
        let version = *elst.first()?;
        let count = be_u32(elst, 4)? as usize;
        let mut fix = EditCorrection::default();
        for i in 0..count {
            let (duration, media_time) = if version == 1 {
                let at = 8 + i * 20;
                (be_u64(elst, at)? as f64, be_u64(elst, at + 8)? as i64)
            } else {
                let at = 8 + i * 12;
                (
                    f64::from(be_u32(elst, at)?),
                    i64::from(be_u32(elst, at + 4)? as i32),
                )
            };
            if media_time < 0 {
                fix.leading_silence += duration / movie_scale;
            } else {
                fix.skip = media_time as f64 / media_scale;
                break;
            }
        }
        return Some(fix);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bx(kind: &[u8; 4], content: &[u8]) -> Vec<u8> {
        let mut v = ((content.len() + 8) as u32).to_be_bytes().to_vec();
        v.extend_from_slice(kind);
        v.extend_from_slice(content);
        v
    }

    fn full(version: u8, rest: &[u8]) -> Vec<u8> {
        let mut v = vec![version, 0, 0, 0];
        v.extend_from_slice(rest);
        v
    }

    #[test]
    fn reads_audio_edit_list() {
        // mvhd v0 : création, modification, échelle 1000.
        let mvhd = bx(
            b"mvhd",
            &full(0, &[0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x03, 0xE8, 0, 0, 0, 0]),
        );
        // mdhd v0 : échelle 48000.
        let mdhd = bx(
            b"mdhd",
            &full(0, &[0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xBB, 0x80, 0, 0, 0, 0]),
        );
        let hdlr = bx(b"hdlr", &full(0, &[0, 0, 0, 0, b's', b'o', b'u', b'n']));
        // elst : une édition vide de 500 (0,5 s) puis media_time 1024.
        let mut e = full(0, &2u32.to_be_bytes());
        e.extend_from_slice(&500u32.to_be_bytes());
        e.extend_from_slice(&(-1i32).to_be_bytes());
        e.extend_from_slice(&[0, 1, 0, 0]);
        e.extend_from_slice(&1000u32.to_be_bytes());
        e.extend_from_slice(&1024i32.to_be_bytes());
        e.extend_from_slice(&[0, 1, 0, 0]);
        let edts = bx(b"edts", &bx(b"elst", &e));
        let mdia = bx(b"mdia", &[mdhd, hdlr].concat());
        let trak = bx(b"trak", &[edts, mdia].concat());
        let file = [bx(b"ftyp", b"isom"), bx(b"moov", &[mvhd, trak].concat())].concat();
        let fix = audio_edit(&file).unwrap();
        assert!((fix.leading_silence - 0.5).abs() < 1e-12);
        assert!((fix.skip - 1024.0 / 48_000.0).abs() < 1e-12);
        assert_eq!(audio_edit(b"ID3 pas un mp4"), None);
    }
}
