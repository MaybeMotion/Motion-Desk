//! Generates the toolbar/store icons (PNG) from the default theme: a soft
//! accent orb on a rounded tile. No image crates; just a minimal PNG writer.

use std::io::Write;

use motion_theme::Theme;

use crate::color::C;

pub fn png(size: u32, theme: &Theme) -> Vec<u8> {
    let bg = C::from(theme.colors.background);
    let accent = C::from(theme.colors.accent);
    let s = size as f32;
    let radius = s * 0.24;
    let mut raw = Vec::with_capacity(((size * 4 + 1) * size) as usize);
    for y in 0..size {
        raw.push(0); // filter: none
        for x in 0..size {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            // Rounded-rect coverage (anti-aliased).
            let qx = (px - s / 2.0).abs() - (s / 2.0 - radius);
            let qy = (py - s / 2.0).abs() - (s / 2.0 - radius);
            let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - radius;
            let tile = (0.5 - outside).clamp(0.0, 1.0);
            // Orb: accent fading softly to the background (feathered edge).
            let d = ((px - s * 0.5).powi(2) + (py - s * 0.5).powi(2)).sqrt() / (s * 0.34);
            let orb = (1.0 - ((d - 0.75) / 0.35)).clamp(0.0, 1.0);
            let orb = orb * orb * (3.0 - 2.0 * orb);
            let c = bg.mix(accent, orb);
            let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
            raw.extend_from_slice(&[q(c.r), q(c.g), q(c.b), q(tile)]);
        }
    }
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::best());
    z.write_all(&raw).unwrap();
    let idat = z.finish().unwrap();

    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&size.to_be_bytes());
    ihdr.extend_from_slice(&size.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]); // 8-bit RGBA
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"IDAT", &idat);
    chunk(&mut out, b"IEND", &[]);
    out
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let start = out.len();
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let crc = crc32(&out[start..]);
    out.extend_from_slice(&crc.to_be_bytes());
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut c = 0xFFFF_FFFFu32;
    for &b in bytes {
        c ^= b as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
        }
    }
    !c
}
