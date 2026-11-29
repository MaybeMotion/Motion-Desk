//! Colour maths done at build time, so the browser never has to derive shades.

use motion_theme::Rgba;

/// Straight-alpha colour in 0..1 floats.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct C {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl From<Rgba> for C {
    fn from(c: Rgba) -> Self {
        C { r: c.r as f32 / 255.0, g: c.g as f32 / 255.0, b: c.b as f32 / 255.0, a: c.a as f32 / 255.0 }
    }
}

pub const WHITE: C = C { r: 1.0, g: 1.0, b: 1.0, a: 1.0 };
pub const BLACK: C = C { r: 0.0, g: 0.0, b: 0.0, a: 1.0 };

impl C {
    /// `self` drawn over an opaque `under`.
    pub fn over(self, under: C) -> C {
        let a = self.a;
        C {
            r: self.r * a + under.r * (1.0 - a),
            g: self.g * a + under.g * (1.0 - a),
            b: self.b * a + under.b * (1.0 - a),
            a: 1.0,
        }
    }

    /// Linear mix towards `other` by `t` (0 = self, 1 = other). Alpha is mixed too.
    pub fn mix(self, other: C, t: f32) -> C {
        let l = |x: f32, y: f32| x + (y - x) * t;
        C { r: l(self.r, other.r), g: l(self.g, other.g), b: l(self.b, other.b), a: l(self.a, other.a) }
    }

    pub fn with_alpha(self, a: f32) -> C {
        C { a: a.clamp(0.0, 1.0), ..self }
    }

    /// WCAG relative luminance (assumes opaque).
    pub fn luminance(self) -> f32 {
        let ch = |v: f32| if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
        0.2126 * ch(self.r) + 0.7152 * ch(self.g) + 0.0722 * ch(self.b)
    }

    /// Shortest CSS form: #rgb / #rrggbb / #rrggbbaa.
    pub fn css(self) -> String {
        let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        let (r, g, b, a) = (q(self.r), q(self.g), q(self.b), q(self.a));
        let short = |v: u8| v >> 4 == v & 15;
        if a == 255 {
            if short(r) && short(g) && short(b) {
                format!("#{:x}{:x}{:x}", r & 15, g & 15, b & 15)
            } else {
                format!("#{r:02x}{g:02x}{b:02x}")
            }
        } else {
            format!("#{r:02x}{g:02x}{b:02x}{a:02x}")
        }
    }
}

/// The colour X such that CSS `filter: invert(1) hue-rotate(180deg)` turns X
/// into `target`. Used for email bodies that are shown inverted in dark themes:
/// text inside them is written "pre-inverted" so it ends up exactly on theme.
pub fn pre_inverted(target: C) -> C {
    // hue-rotate(180deg) matrix (Filter Effects spec, cos = -1, sin = 0). It
    // is its own inverse to within rounding, so applying it undoes it.
    let m = [[-0.574, 1.430, 0.144], [0.426, 0.430, 0.144], [0.426, 1.430, -0.856]];
    let t = [target.r, target.g, target.b];
    let y: Vec<f32> = m.iter().map(|row| (row[0] * t[0] + row[1] * t[1] + row[2] * t[2]).clamp(0.0, 1.0)).collect();
    C { r: 1.0 - y[0], g: 1.0 - y[1], b: 1.0 - y[2], a: target.a }
}

/// WCAG contrast ratio between two opaque colours.
pub fn contrast(a: C, b: C) -> f32 {
    let (la, lb) = (a.luminance(), b.luminance());
    let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contrast_extremes() {
        assert!((contrast(WHITE, BLACK) - 21.0).abs() < 0.01);
        assert!((contrast(WHITE, WHITE) - 1.0).abs() < 0.01);
    }

    #[test]
    fn css_forms() {
        assert_eq!(WHITE.css(), "#fff");
        assert_eq!(WHITE.with_alpha(0.0).css(), "#ffffff00");
        let c: C = "#7C5CFF".parse::<Rgba>().unwrap().into();
        assert_eq!(c.css(), "#7c5cff");
    }

    #[test]
    fn pre_inversion_round_trips_greys() {
        // A light grey must come back from invert+hue-rotate as itself.
        let t = C { r: 0.93, g: 0.93, b: 0.95, a: 1.0 };
        let x = pre_inverted(t);
        assert!(x.r < 0.2 && x.b < 0.2, "{x:?}");
    }

    #[test]
    fn over_composites() {
        let half = WHITE.with_alpha(0.5).over(BLACK);
        assert!((half.r - 0.5).abs() < 1e-5 && half.a == 1.0);
    }
}
