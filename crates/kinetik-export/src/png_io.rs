//! Lecture/écriture PNG RGBA (sRGB) : 8 bits, et 16 bits pour les séquences de compositing.

use kinetik_render::Image;
use std::fmt;
use std::io::BufWriter;
use std::path::{Path, PathBuf};

/// Erreur PNG.
#[derive(Debug)]
pub enum PngError {
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    Encode {
        path: PathBuf,
        message: String,
    },
    Decode {
        path: PathBuf,
        message: String,
    },
}

impl fmt::Display for PngError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PngError::Io { path, source } => write!(f, "{} : {source}", path.display()),
            PngError::Encode { path, message } => {
                write!(f, "{} : encodage PNG : {message}", path.display())
            }
            PngError::Decode { path, message } => {
                write!(f, "{} : lecture PNG : {message}", path.display())
            }
        }
    }
}

impl std::error::Error for PngError {}

/// Écrit une image en PNG RGBA 8 bits, marquée sRGB.
pub fn write_png(path: impl AsRef<Path>, img: &Image) -> Result<(), PngError> {
    write_png_depth(path.as_ref(), img, false)
}

/// Écrit une image en PNG RGBA 16 bits, marquée sRGB (séquences pour le compositing). Chaque
/// valeur 8 bits `v` devient `v × 257` : 0 et 255 restent exactement noir/blanc, opaque/vide.
pub fn write_png16(path: impl AsRef<Path>, img: &Image) -> Result<(), PngError> {
    write_png_depth(path.as_ref(), img, true)
}

/// Pixels RGBA 8 bits → RGBA 16 bits gros-boutiste (ordre des octets du PNG).
pub fn widen16(pixels: &[u8]) -> Vec<u8> {
    pixels
        .iter()
        .flat_map(|&v| (u16::from(v) * 257).to_be_bytes())
        .collect()
}

fn write_png_depth(path: &Path, img: &Image, wide: bool) -> Result<(), PngError> {
    let enc_err = |e: png::EncodingError| PngError::Encode {
        path: path.to_owned(),
        message: e.to_string(),
    };
    let file = std::fs::File::create(path).map_err(|source| PngError::Io {
        path: path.to_owned(),
        source,
    })?;
    let mut encoder = png::Encoder::new(BufWriter::new(file), img.width, img.height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(if wide {
        png::BitDepth::Sixteen
    } else {
        png::BitDepth::Eight
    });
    encoder.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
    let mut writer = encoder.write_header().map_err(enc_err)?;
    if wide {
        writer
            .write_image_data(&widen16(&img.pixels))
            .map_err(enc_err)?;
    } else {
        writer.write_image_data(&img.pixels).map_err(enc_err)?;
    }
    writer.finish().map_err(enc_err)
}

/// Lit un PNG 8 bits (RGBA ou RGB) en image RGBA.
pub fn read_png(path: impl AsRef<Path>) -> Result<Image, PngError> {
    let path = path.as_ref();
    let dec_err = |m: String| PngError::Decode {
        path: path.to_owned(),
        message: m,
    };
    let file = std::fs::File::open(path).map_err(|source| PngError::Io {
        path: path.to_owned(),
        source,
    })?;
    let decoder = png::Decoder::new(std::io::BufReader::new(file));
    let mut reader = decoder.read_info().map_err(|e| dec_err(e.to_string()))?;
    let size = reader
        .output_buffer_size()
        .ok_or_else(|| dec_err("image trop grande".into()))?;
    let mut buf = vec![0; size];
    let info = reader
        .next_frame(&mut buf)
        .map_err(|e| dec_err(e.to_string()))?;
    if info.bit_depth != png::BitDepth::Eight {
        return Err(dec_err(format!(
            "profondeur {:?} non prise en charge",
            info.bit_depth
        )));
    }
    let data = &buf[..info.buffer_size()];
    let pixels = match info.color_type {
        png::ColorType::Rgba => data.to_vec(),
        png::ColorType::Rgb => data
            .chunks_exact(3)
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        other => {
            return Err(dec_err(format!(
                "type de couleur {other:?} non pris en charge"
            )));
        }
    };
    Ok(Image {
        width: info.width,
        height: info.height,
        pixels,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn png_roundtrip() {
        let mut img = Image::new(5, 3);
        for (i, p) in img.pixels.iter_mut().enumerate() {
            *p = (i * 17 % 256) as u8;
        }
        let path = std::env::temp_dir().join(format!("kinetik-png-{}.png", std::process::id()));
        write_png(&path, &img).unwrap();
        assert_eq!(read_png(&path).unwrap(), img);
        std::fs::remove_file(&path).unwrap();
        assert!(read_png("/nonexistent.png").is_err());
    }
}
