#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    pub const fn from_hex(hex: u32) -> Self {
        Self {
            r: ((hex >> 16) & 0xFF) as u8,
            g: ((hex >> 8) & 0xFF) as u8,
            b: (hex & 0xFF) as u8,
            a: 255,
        }
    }

    pub fn with_alpha(self, a: u8) -> Self {
        Self { a, ..self }
    }

    pub fn luminance(self) -> f32 {
        let r = self.r as f32 / 255.0;
        let g = self.g as f32 / 255.0;
        let b = self.b as f32 / 255.0;
        0.2126 * r + 0.7152 * g + 0.0722 * b
    }

    pub fn to_hsl(self) -> Hsl {
        let r = self.r as f32 / 255.0;
        let g = self.g as f32 / 255.0;
        let b = self.b as f32 / 255.0;
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let l = (max + min) / 2.0;

        if (max - min).abs() < 1e-6 {
            return Hsl { h: 0.0, s: 0.0, l };
        }

        let d = max - min;
        let s = if l > 0.5 {
            d / (2.0 - max - min)
        } else {
            d / (max + min)
        };
        let h = if (max - r).abs() < 1e-6 {
            let mut v = (g - b) / d;
            if g < b {
                v += 6.0;
            }
            v
        } else if (max - g).abs() < 1e-6 {
            (b - r) / d + 2.0
        } else {
            (r - g) / d + 4.0
        };

        Hsl { h: h * 60.0, s, l }
    }

    pub fn lerp(a: Color, b: Color, t: f32) -> Color {
        let t = t.clamp(0.0, 1.0);
        Color {
            r: (a.r as f32 + (b.r as f32 - a.r as f32) * t) as u8,
            g: (a.g as f32 + (b.g as f32 - a.g as f32) * t) as u8,
            b: (a.b as f32 + (b.b as f32 - a.b as f32) * t) as u8,
            a: (a.a as f32 + (b.a as f32 - a.a as f32) * t) as u8,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Hsl {
    pub h: f32,
    pub s: f32,
    pub l: f32,
}

impl Hsl {
    pub fn to_color(self) -> Color {
        if self.s.abs() < 1e-6 {
            let v = (self.l * 255.0).clamp(0.0, 255.0) as u8;
            return Color::new(v, v, v);
        }
        let q = if self.l < 0.5 {
            self.l * (1.0 + self.s)
        } else {
            self.l + self.s - self.l * self.s
        };
        let p = 2.0 * self.l - q;
        let h = self.h / 360.0;
        let r = hue_to_rgb(p, q, h + 1.0 / 3.0);
        let g = hue_to_rgb(p, q, h);
        let b = hue_to_rgb(p, q, h - 1.0 / 3.0);
        Color::new(
            (r * 255.0).clamp(0.0, 255.0) as u8,
            (g * 255.0).clamp(0.0, 255.0) as u8,
            (b * 255.0).clamp(0.0, 255.0) as u8,
        )
    }

    pub fn lighten(self, amount: f32) -> Self {
        Self {
            l: (self.l + amount).clamp(0.0, 1.0),
            ..self
        }
    }

    pub fn darken(self, amount: f32) -> Self {
        Self {
            l: (self.l - amount).clamp(0.0, 1.0),
            ..self
        }
    }

    pub fn shift_hue(self, degrees: f32) -> Self {
        Self {
            h: (self.h + degrees).rem_euclid(360.0),
            ..self
        }
    }
}

fn hue_to_rgb(p: f32, q: f32, mut t: f32) -> f32 {
    if t < 0.0 {
        t += 1.0;
    }
    if t > 1.0 {
        t -= 1.0;
    }
    if t < 1.0 / 6.0 {
        return p + (q - p) * 6.0 * t;
    }
    if t < 1.0 / 2.0 {
        return q;
    }
    if t < 2.0 / 3.0 {
        return p + (q - p) * (2.0 / 3.0 - t) * 6.0;
    }
    p
}

/// Full UI palette derived from two colors + opacity.
#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub bg_base: Color,
    pub bg_surface: Color,
    pub bg_input: Color,
    pub bg_selected: Color,
    pub fg_primary: Color,
    pub fg_secondary: Color,
    pub fg_dim: Color,
    pub fg_bright: Color,
    pub accent: Color,
    pub accent_dim: Color,
    pub accent_hover: Color,
    pub border: Color,
    pub separator: Color,
    pub success: Color,
    pub success_dim: Color,
    pub warning: Color,
    pub error_color: Color,
    pub badge_bg: Color,
    pub badge_fg: Color,
    pub accent_bar: Color,
}

pub fn generate(fg: Color, bg: Color, opacity: f32) -> Palette {
    generate_with_accent(fg, bg, opacity, None)
}

pub fn generate_with_accent(
    fg: Color,
    bg: Color,
    opacity: f32,
    accent_override: Option<Color>,
) -> Palette {
    let alpha = (opacity * 255.0).clamp(0.0, 255.0) as u8;
    let is_dark = bg.luminance() < fg.luminance();
    let fg_hsl = fg.to_hsl();
    let bg_hsl = bg.to_hsl();
    let accent = accent_override.unwrap_or_else(|| derive_accent(fg_hsl, bg_hsl, is_dark));

    if is_dark {
        let accent_hsl = accent.to_hsl();
        Palette {
            bg_base: bg.with_alpha(alpha),
            bg_surface: bg_hsl.lighten(0.03).to_color().with_alpha(alpha),
            bg_input: bg_hsl.lighten(0.06).to_color().with_alpha(alpha),
            bg_selected: bg_hsl.lighten(0.10).to_color().with_alpha(alpha),
            fg_primary: fg,
            fg_secondary: Color::lerp(fg, bg, 0.28),
            fg_dim: Color::lerp(fg, bg, 0.55),
            fg_bright: fg_hsl.lighten(0.15).to_color(),
            accent,
            accent_dim: accent_hsl.darken(0.15).to_color().with_alpha(180),
            accent_hover: accent_hsl.lighten(0.10).to_color(),
            border: bg_hsl.lighten(0.08).to_color().with_alpha(100),
            separator: bg_hsl.lighten(0.15).to_color().with_alpha(80),
            success: Color::new(0x4A, 0xDE, 0x80),
            success_dim: Color::new(0x4A, 0xDE, 0x80).with_alpha(30),
            warning: Color::new(0xE8, 0xB0, 0x30),
            error_color: Color::new(0xE0, 0x50, 0x50),
            badge_bg: bg_hsl.lighten(0.14).to_color(),
            badge_fg: Color::lerp(fg, bg, 0.10),
            accent_bar: accent,
        }
    } else {
        let accent_hsl = accent.to_hsl();
        Palette {
            bg_base: bg.with_alpha(alpha),
            bg_surface: bg_hsl.darken(0.03).to_color().with_alpha(alpha),
            bg_input: bg_hsl.darken(0.05).to_color().with_alpha(alpha),
            bg_selected: bg_hsl.darken(0.08).to_color().with_alpha(alpha),
            fg_primary: fg,
            fg_secondary: Color::lerp(fg, bg, 0.28),
            fg_dim: Color::lerp(fg, bg, 0.55),
            fg_bright: fg_hsl.darken(0.15).to_color(),
            accent,
            accent_dim: accent_hsl.lighten(0.15).to_color().with_alpha(180),
            accent_hover: accent_hsl.darken(0.08).to_color(),
            border: bg_hsl.darken(0.08).to_color().with_alpha(100),
            separator: bg_hsl.darken(0.12).to_color().with_alpha(80),
            success: Color::new(0x30, 0x90, 0x50),
            success_dim: Color::new(0x30, 0x90, 0x50).with_alpha(30),
            warning: Color::new(0xB0, 0x80, 0x10),
            error_color: Color::new(0xC0, 0x30, 0x30),
            badge_bg: bg_hsl.darken(0.10).to_color(),
            badge_fg: Color::lerp(fg, bg, 0.10),
            accent_bar: accent,
        }
    }
}

fn derive_accent(fg: Hsl, bg: Hsl, is_dark: bool) -> Color {
    let hue_diff = (fg.h - bg.h).abs();
    if fg.s < 0.08 && bg.s < 0.08 {
        // monochrome inputs: vibrant amber accent
        let h = 30.0;
        let s = 0.85;
        let l = if is_dark { 0.65 } else { 0.45 };
        return Hsl { h, s, l }.to_color();
    }
    if hue_diff > 30.0 {
        let mid_h = ((fg.h + bg.h) / 2.0).rem_euclid(360.0);
        let boosted = (mid_h + 30.0).rem_euclid(360.0);
        let s = (fg.s.max(bg.s) + 0.2).min(0.85);
        let l = if is_dark { 0.65 } else { 0.45 };
        Hsl { h: boosted, s, l }.to_color()
    } else {
        let base_h = if fg.s > bg.s { fg.h } else { bg.h };
        let shifted = (base_h + 60.0).rem_euclid(360.0);
        let s = 0.70;
        let l = if is_dark { 0.65 } else { 0.45 };
        Hsl { h: shifted, s, l }.to_color()
    }
}

pub fn ease_out_cubic(t: f32) -> f32 {
    let t = 1.0 - t;
    1.0 - t * t * t
}

pub fn sin_breath(t: f64) -> f32 {
    ((t * std::f64::consts::PI).sin() * 0.5 + 0.5) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dark_theme_detection() {
        let p = generate(
            Color::new(0xE0, 0xDE, 0xF4),
            Color::new(0x19, 0x17, 0x24),
            0.92,
        );
        assert!(p.bg_base.a < 255);
        assert!(p.fg_primary.luminance() > p.bg_base.luminance());
    }

    #[test]
    fn light_theme_detection() {
        let p = generate(
            Color::new(0x20, 0x20, 0x20),
            Color::new(0xF0, 0xF0, 0xF0),
            1.0,
        );
        assert!(p.fg_primary.luminance() < p.bg_base.luminance());
    }

    #[test]
    fn monochrome_accent_fallback() {
        let p = generate(
            Color::new(0xD0, 0xD0, 0xD0),
            Color::new(0x18, 0x18, 0x18),
            0.92,
        );
        let hsl = p.accent.to_hsl();
        assert!(
            hsl.s > 0.5,
            "accent should be saturated for monochrome input"
        );
    }

    #[test]
    fn accent_override_is_used() {
        let forced = Color::new(0x33, 0x66, 0xFF);
        let p = generate_with_accent(
            Color::new(0xE0, 0xDE, 0xF4),
            Color::new(0x19, 0x17, 0x24),
            0.92,
            Some(forced),
        );

        assert_eq!(p.accent, forced);
        assert_eq!(p.accent_bar, forced);
    }

    #[test]
    fn hsl_roundtrip() {
        let c = Color::new(0x80, 0x40, 0xC0);
        let hsl = c.to_hsl();
        let back = hsl.to_color();
        assert!((c.r as i16 - back.r as i16).unsigned_abs() <= 1);
        assert!((c.g as i16 - back.g as i16).unsigned_abs() <= 1);
        assert!((c.b as i16 - back.b as i16).unsigned_abs() <= 1);
    }
}
