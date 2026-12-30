use crate::double_text;

#[derive(Clone, Debug, PartialEq)]
pub enum ColorRef {
    Token(String),
    Rgba(u32),
    Themed(Box<ColorRef>, Box<ColorRef>),
    Alpha(Box<ColorRef>, f64),
    Fixed(Box<ColorRef>, f64),
    Shade(Box<ColorRef>, f64),
    Blend(Box<ColorRef>, Box<ColorRef>, f64, BlendMode),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BlendMode {
    Premultiplied,
    Rgb,
    Hsb,
}

impl ColorRef {
    pub const MAX_LENGTH: usize = 64;

    pub(crate) fn fits(s: &str) -> bool {
        s.len() <= Self::MAX_LENGTH
            || s.len() <= 160 && (s.starts_with("mix") && loom_strings::characters(&s[2..]).next() == Some("x") || s.contains("|mix"))
    }

    pub fn parse(s: &str) -> Option<ColorRef> {
        if s.is_empty() || s == "clear" || s == "none" || !Self::fits(s) {
            return None;
        }
        if let Some((light, dark)) = s.split_once('|') {
            if dark.contains('|') {
                return None;
            }
            return Some(ColorRef::Themed(Box::new(Self::side(light)?), Box::new(Self::side(dark)?)));
        }
        Self::side(s)
    }

    fn side(side: &str) -> Option<ColorRef> {
        if let Some((args, mode)) = side
            .strip_prefix("mix(")
            .map(|a| (a, BlendMode::Rgb))
            .or_else(|| side.strip_prefix("mixhsb(").map(|a| (a, BlendMode::Hsb)))
        {
            let (a, rest) = Self::next_color(args)?;
            let (b, rest) = Self::next_color(rest)?;
            let (amount, tail) = rest.split_once(')')?;
            let t: f64 = amount.parse().ok()?;
            if !t.is_finite() {
                return None;
            }
            let mixed = Self::Blend(Box::new(a), Box::new(b), t.clamp(0., 1.), mode);
            return if tail.is_empty() { Some(mixed) } else { Self::fade(mixed, tail.strip_prefix('@')?) };
        }
        if let Some((a, rest)) = side.split_once('+') {
            let (b, amount) = rest.rsplit_once('~')?;
            if rest.contains('+') {
                return None;
            }
            return Self::operand(a)?.blend(Self::operand(b)?, amount.parse().ok()?, BlendMode::Premultiplied);
        }
        Self::operand(side)
    }

    fn next_color(s: &str) -> Option<(Self, &str)> {
        let mut depth = 0usize;
        for (i, b) in s.bytes().enumerate() {
            match b {
                b'(' => depth += 1,
                b')' => depth = depth.checked_sub(1)?,
                b',' if depth == 0 => return Some((Self::side(&s[..i])?, &s[i + 1..])),
                _ => {}
            }
        }
        None
    }

    fn operand(side: &str) -> Option<Self> {
        let (base, opacity) = side.split_once('@').map_or((side, None), |(b, o)| (b, Some(o)));
        let color = if let Some((name, factor)) = base.split_once('*') {
            Self::base(name)?.shaded(factor.parse().ok()?)?
        } else {
            Self::base(base)?
        };
        match opacity {
            Some(o) => Self::fade(color, o),
            None => Some(color),
        }
    }

    fn fade(base: Self, opacity: &str) -> Option<Self> {
        if let Some(alpha) = opacity.strip_prefix('=') {
            return Self::with_alpha(base, alpha.parse().ok()?);
        }
        let o: f64 = opacity.parse().ok()?;
        if !o.is_finite() {
            return None;
        }
        Some(Self::with_opacity(base, o))
    }

    fn base(base: &str) -> Option<ColorRef> {
        if base.is_empty() {
            return None;
        }
        let Some(hex) = base.strip_prefix('#').filter(|_| loom_strings::character_length(base) == 1) else {
            return Some(ColorRef::Token(base.to_owned()));
        };
        let mut n = u32::from_str_radix(hex, 16).ok()?;
        match hex.chars().count() {
            6 => n = (n << 8) | 0xff,
            8 => {}
            3 => {
                let (r, g, b) = ((n >> 8) & 0xf, (n >> 4) & 0xf, n & 0xf);
                n = ((r * 17) << 24) | ((g * 17) << 16) | ((b * 17) << 8) | 0xff;
            }
            _ => return None,
        }
        Some(ColorRef::Rgba(n))
    }

    fn channels(v: u32) -> [f64; 4] {
        v.to_be_bytes().map(|b| f64::from(b) / 255.)
    }

    fn packed(v: [f64; 4]) -> Self {
        Self::Rgba(u32::from_be_bytes(v.map(|c| (c.clamp(0., 1.) * 255.).round() as u8)))
    }

    pub fn shaded(self, factor: f64) -> Option<Self> {
        if !factor.is_finite() {
            return None;
        }
        let k = factor.clamp(0., 4.);
        if k == 1. {
            return Some(self);
        }
        Some(match self {
            Self::Rgba(v) => {
                let mut c = Self::channels(v);
                let peak = c[0].max(c[1]).max(c[2]);
                if peak > 0. {
                    let scale = (peak * k).min(1.) / peak;
                    for x in &mut c[..3] {
                        *x *= scale;
                    }
                }
                Self::packed(c)
            }
            Self::Token(_) => Self::Shade(Box::new(self), k),
            Self::Shade(base, old) => base.shaded(old * k)?,
            Self::Fixed(base, o) => Self::with_alpha(base.shaded(k)?, o)?,
            Self::Alpha(base, o) => Self::with_opacity(base.shaded(k)?, o),
            Self::Themed(l, d) => Self::Themed(Box::new(l.shaded(k)?), Box::new(d.shaded(k)?)),
            Self::Blend(a, b, t, mode) => a.shaded(k)?.blend(b.shaded(k)?, t, mode)?,
        })
    }

    fn is_mix(&self) -> bool {
        match self {
            Self::Blend(..) => true,
            Self::Fixed(base, _) | Self::Alpha(base, _) | Self::Shade(base, _) => base.is_mix(),
            Self::Themed(l, d) => l.is_mix() || d.is_mix(),
            _ => false,
        }
    }

    pub fn blend(self, other: Self, amount: f64, mode: BlendMode) -> Option<Self> {
        if !amount.is_finite() {
            return None;
        }
        let t = amount.clamp(0., 1.);
        if t == 0. {
            return Some(self);
        }
        if t == 1. {
            return Some(other);
        }
        let themed = |a: Self, b: Self, c: Self, d: Self| {
            Some(Self::Themed(Box::new(a.blend(c, t, mode)?), Box::new(b.blend(d, t, mode)?)))
        };
        match (self, other) {
            (Self::Themed(a, b), Self::Themed(c, d)) => themed(*a, *b, *c, *d),
            (Self::Themed(a, b), y) => themed(*a, *b, y.clone(), y),
            (x, Self::Themed(c, d)) => themed(x.clone(), x, *c, *d),
            (Self::Rgba(x), Self::Rgba(y)) if mode == BlendMode::Premultiplied => {
                let (a, b) = (Self::channels(x), Self::channels(y));
                let alpha = a[3] + (b[3] - a[3]) * t;
                if alpha <= 0. {
                    return Some(Self::Rgba(0));
                }
                let mut c = [0., 0., 0., alpha];
                for i in 0..3 {
                    let from = a[i] * a[3];
                    c[i] = (from + (b[i] * b[3] - from) * t) / alpha;
                }
                Some(Self::packed(c))
            }
            (a, b) if mode == BlendMode::Premultiplied && (a.is_mix() || b.is_mix()) => None,
            (a, b) => Some(Self::Blend(Box::new(a), Box::new(b), t, mode)),
        }
    }

    pub fn with_alpha(color: ColorRef, alpha: f64) -> Option<ColorRef> {
        if !alpha.is_finite() {
            return None;
        }
        let alpha = alpha.clamp(0., 1.);
        let byte = alpha * 255.;
        Some(match color {
            ColorRef::Rgba(value) if byte == byte.round() => ColorRef::Rgba((value & 0xffffff00) | byte as u32),
            ColorRef::Themed(light, dark) => {
                ColorRef::Themed(Box::new(Self::with_alpha(*light, alpha)?), Box::new(Self::with_alpha(*dark, alpha)?))
            }
            ColorRef::Alpha(base, _) | ColorRef::Fixed(base, _) => Self::with_alpha(*base, alpha)?,
            Self::Blend(_, _, _, BlendMode::Premultiplied) => return None,
            _ => ColorRef::Fixed(Box::new(color), alpha),
        })
    }

    pub fn with_opacity(c: ColorRef, opacity: f64) -> ColorRef {
        let o = if opacity.is_finite() { opacity.clamp(0.0, 1.0) } else { 1.0 };
        match c {
            ColorRef::Rgba(v) => {
                let a = (f64::from(v & 0xff) * o).round();
                ColorRef::Rgba((v & 0xffff_ff00) | a as u32)
            }
            ColorRef::Fixed(base, existing) => ColorRef::Fixed(base, existing * o),
            ColorRef::Alpha(base, existing) => {
                if o == 1.0 {
                    ColorRef::Alpha(base, existing)
                } else {
                    ColorRef::Alpha(base, existing * o)
                }
            }
            ColorRef::Themed(l, d) => {
                ColorRef::Themed(Box::new(Self::with_opacity(*l, o)), Box::new(Self::with_opacity(*d, o)))
            }
            Self::Blend(a, b, t, BlendMode::Premultiplied) => Self::Blend(
                Box::new(Self::with_opacity(*a, o)),
                Box::new(Self::with_opacity(*b, o)),
                t,
                BlendMode::Premultiplied,
            ),
            _ if o == 1.0 => c,
            _ => ColorRef::Alpha(Box::new(c), o),
        }
    }

    pub fn string(&self) -> String {
        match self {
            Self::Shade(base, k) => format!("{}*{}", base.string(), Self::format(*k)),
            Self::Blend(a, b, t, mode) => {
                let (a, b, t) = (a.string(), b.string(), Self::format(*t));
                match mode {
                    BlendMode::Premultiplied => format!("{a}+{b}~{t}"),
                    BlendMode::Rgb => format!("mix({a},{b},{t})"),
                    BlendMode::Hsb => format!("mixhsb({a},{b},{t})"),
                }
            }
            ColorRef::Token(t) => t.clone(),
            ColorRef::Rgba(v) => format!("#{v:08x}"),
            ColorRef::Themed(l, d) => format!("{}|{}", l.string(), d.string()),
            ColorRef::Fixed(base, o) => format!("{}@={}", base.string(), Self::format(*o)),
            ColorRef::Alpha(base, o) => format!("{}@{}", base.string(), Self::format(*o)),
        }
    }

    fn format(o: f64) -> String {
        double_text((o * 10000.0).round() / 10000.0)
    }

    pub fn tokens(&self) -> Vec<&str> {
        match self {
            ColorRef::Token(name) => vec![name],
            ColorRef::Rgba(_) => vec![],
            Self::Blend(l, d, _, _) | ColorRef::Themed(l, d) => {
                let mut out = l.tokens();
                out.extend(d.tokens());
                out
            }
            Self::Shade(base, _) | ColorRef::Alpha(base, _) | ColorRef::Fixed(base, _) => base.tokens(),
        }
    }

    pub fn hsl(h: f64, s: f64, l: f64, a: f64) -> u32 {
        let clamp = |x: f64| if x.is_finite() { x.clamp(0.0, 1.0) } else { 0.0 };
        let hue = if h.is_finite() { ((h % 360.0) + 360.0) % 360.0 / 360.0 } else { 0.0 };
        let (sat, lig) = (clamp(s / 100.0), clamp(l / 100.0));
        let q = if lig < 0.5 { lig * (1.0 + sat) } else { lig + sat - lig * sat };
        let p = 2.0 * lig - q;
        let channel = |t0: f64| -> u32 {
            let mut t = t0;
            if t < 0.0 {
                t += 1.0;
            }
            if t > 1.0 {
                t -= 1.0;
            }
            let v = if t < 1.0 / 6.0 {
                p + (q - p) * 6.0 * t
            } else if t < 0.5 {
                q
            } else if t < 2.0 / 3.0 {
                p + (q - p) * (2.0 / 3.0 - t) * 6.0
            } else {
                p
            };
            (clamp(v) * 255.0).round() as u32
        };
        (channel(hue + 1.0 / 3.0) << 24)
            | (channel(hue) << 16)
            | (channel(hue - 1.0 / 3.0) << 8)
            | (clamp(a) * 255.0).round() as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_prints() {
        assert_eq!(ColorRef::parse("#abc").unwrap().string(), "#aabbccff");
        assert_eq!(ColorRef::parse("#102030@0.5").unwrap().string(), "#10203080");
        assert_eq!(ColorRef::parse("accent@0.25|label").unwrap().string(), "accent@0.25|label");
        assert_eq!(ColorRef::parse("#12345"), None);
        assert_eq!(ColorRef::parse("a|b|c"), None);
        assert_eq!(ColorRef::parse("clear"), None);
        assert_eq!(ColorRef::parse("#\u{e33}fff"), Some(ColorRef::Token("#\u{e33}fff".into())));
        assert_eq!(ColorRef::hsl(0.0, 100.0, 50.0, 1.0), 0xff0000ff);
    }
}
