//! The glass that takes its colours from the desktop's picture ("hintergrund"). They are in %ProgramData%\WinRust\wallpaper.txt:
//! one line, `r g b` of the tint and `r g b` of the accent. Whoever paints the desktop writes it: a wallpaper program of its
//! own (tapete.exe), else WinRust (`wallpaper.rs`). Without the file the look is that of "frost".
use super::cache::Cached;
use super::variants::{FROST, PICTURE, Tone, VARIANTS, Variant, fixed_pal};
use super::{Pal, broadcast, data_dir, mix, rgb, storage::{read_file_in, write_file_in}};
use std::{path::Path, sync::Mutex};

/// Tint and accent, red first.
pub type Colors = [u8; 6];
const FILE: &str = "wallpaper.txt";
const WHITE: u32 = rgb(255, 255, 255);

pub(super) static READ: Cached<Option<Colors>> = Cached::new(FILE, None);

fn parse(text: &str) -> Option<Colors> {
    let mut n = text.trim_start_matches('\u{FEFF}').lines().next()?.split_whitespace().map(|v| v.parse::<u8>().ok());
    let mut all = [0; 6];
    for v in &mut all { *v = n.next()??; }
    n.next().is_none().then_some(all)
}

/// The colours in the file now. WINRUST_WALLPAPER gives them to this process only, like WINRUST_GLASS the look.
pub(super) fn colors() -> Option<Colors> {
    static ENV: std::sync::OnceLock<Option<Colors>> = std::sync::OnceLock::new();
    if let Some(c) = *ENV.get_or_init(|| parse(&std::env::var("WINRUST_WALLPAPER").ok()?)) { return Some(c); }
    READ.get(|t| parse(t?))
}

/// The look for the picture's colours; each one is made once and kept, as the painters hold on to it.
pub(super) fn look() -> (&'static Variant, &'static Pal) {
    type Made = Option<(Colors, &'static Variant, &'static Pal)>;
    static MADE: Mutex<Made> = Mutex::new(None);
    let Some(c) = colors() else { return (&VARIANTS[PICTURE], fixed_pal(PICTURE)) };
    let mut made = MADE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((of, v, p)) = *made {
        if of == c { return (v, p); }
    }
    // a few hundred bytes for each new picture, never given back
    let v: &'static Variant = Box::leak(Box::new(derive(c)));
    let p: &'static Pal = Box::leak(Box::new(v.pal()));
    *made = Some((c, v, p));
    (v, p)
}

/// "frost" in the hue of the picture.
fn derive([r, g, b, ar, ag, ab]: Colors) -> Variant {
    let (h, s, _) = hsl([r, g, b]);
    let vivid = (s / 0.45).min(1.0); // a grey picture gives grey glass
    let light = |l: f32| of_hsl(h, vivid, l);
    let accent = rgb(ar, ag, ab);
    Variant {
        name: "hintergrund", glass: Tone(rgb(r, g, b), 0.58), behind: 0.84, rim: [Tone(light(0.9), 0.62), Tone(light(0.83), 0.34)],
        fill: Tone(light(0.87), 0.12), pick: Tone(light(0.81), 0.26), alert: Tone(accent, 0.24), dim: of_hsl(h, vivid * 0.6, 0.88),
        main: [accent, rgb(r / 3, g / 3, b / 3)], meter: accent, graph: mix(accent, WHITE, 0.35), ..VARIANTS[FROST]
    }
}

/// Hue in degrees, saturation and lightness 0..1.
fn hsl(c: [u8; 3]) -> (f32, f32, f32) {
    let [r, g, b] = c.map(|v| v as f32 / 255.0);
    let (hi, lo) = (r.max(g).max(b), r.min(g).min(b));
    let (l, d) = ((hi + lo) / 2.0, hi - lo);
    if d < 1e-4 { return (0.0, 0.0, l); }
    let h = if hi == r { (g - b) / d + 6.0 } else if hi == g { (b - r) / d + 2.0 } else { (r - g) / d + 4.0 };
    (h * 60.0 % 360.0, d / (1.0 - (2.0 * l - 1.0).abs()), l)
}

fn of_hsl(h: f32, s: f32, l: f32) -> u32 {
    let [r, g, b] = bytes(h, s, l);
    rgb(r, g, b)
}

fn bytes(h: f32, s: f32, l: f32) -> [u8; 3] {
    let a = s * l.min(1.0 - l);
    [0.0, 8.0, 4.0].map(|n: f32| {
        let k = (n + h / 30.0) % 12.0;
        ((l - a * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)) * 255.0 + 0.5) as u8
    })
}

/// The two colours of a picture: its strongest hue, dark, as the tint; the strongest one at least 60 degrees away, bright,
/// as the accent, or the same hue when no other has two hundredths of the weight.
pub fn from_pixels(pixels: impl IntoIterator<Item = [u8; 3]>) -> Colors {
    let (mut bins, mut n) = ([(0.0f32, 0.0f32); 24], 0u32); // weight, weight times the place in the bin; 15 degrees each
    for p in pixels {
        n += 1;
        let (h, s, l) = hsl(p);
        let w = s * (1.0 - (2.0 * l - 1.0).abs());
        let i = (h / 15.0) as usize % 24;
        bins[i].0 += w;
        bins[i].1 += w * (h - i as f32 * 15.0);
    }
    let all: f32 = bins.iter().map(|b| b.0).sum();
    if all < 0.02 * n.max(1) as f32 { return [46, 47, 50, 255, 255, 255]; } // grey: dark glass with a white accent
    let hue = |i: usize| i as f32 * 15.0 + bins[i].1 / bins[i].0.max(f32::MIN_POSITIVE);
    let strongest = |fits: &dyn Fn(usize) -> bool| (0..24).filter(|&i| fits(i)).max_by(|&a, &b| bins[a].0.total_cmp(&bins[b].0));
    let first = strongest(&|_| true).unwrap_or(0);
    let apart = |i: usize| { let d = (hue(i) - hue(first)).abs(); d.min(360.0 - d) >= 60.0 };
    let second = strongest(&|i| bins[i].0 >= 0.02 * all && apart(i)).unwrap_or(first);
    let ([r, g, b], [ar, ag, ab]) = (bytes(hue(first), 0.45, 0.17), bytes(hue(second), 0.85, 0.68));
    [r, g, b, ar, ag, ab]
}

fn write_in(dir: Option<&Path>, c: Colors) -> std::io::Result<bool> {
    if read_file_in(dir, FILE).as_deref().and_then(parse) == Some(c) { return Ok(false); }
    write_file_in(dir, FILE, &format!("{}\n", c.map(|v| v.to_string()).join(" ")))?;
    Ok(true)
}

/// Writes the colours for every program with this glass and tells the open windows, when they are new.
pub fn publish(c: Colors) {
    if write_in(data_dir().as_deref(), c).unwrap_or(false) {
        READ.store(Some(c));
        broadcast();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_gives_its_strongest_hue_and_one_well_apart() {
        let blue = |n| std::iter::repeat_n([30u8, 90, 220], n);
        let near = |c: &[u8], h: f32| { let d = (hsl([c[0], c[1], c[2]]).0 - h).abs(); d.min(360.0 - d) < 8.0 };
        // a blue sky with pink clouds
        let c = from_pixels(blue(700).chain(std::iter::repeat_n([240, 120, 170], 300)));
        assert!(near(&c[..3], 221.0) && near(&c[3..], 335.0), "{c:?}");
        let ((_, s, l), (_, s2, l2)) = (hsl([c[0], c[1], c[2]]), hsl([c[3], c[4], c[5]]));
        assert!((s - 0.45).abs() < 0.03 && (l - 0.17).abs() < 0.01 && (s2 - 0.85).abs() < 0.03 && (l2 - 0.68).abs() < 0.01);
        // too little of the other hue, or one too near: the same hue twice
        for other in [std::iter::repeat_n([240u8, 30, 30], 5), std::iter::repeat_n([60, 30, 220], 400)] {
            let c = from_pixels(blue(700).chain(other));
            assert!(near(&c[..3], 221.0) && near(&c[3..], 221.0), "{c:?}");
        }
        assert_eq!(from_pixels(std::iter::repeat_n([128, 128, 130], 100)), [46, 47, 50, 255, 255, 255]);
    }

    #[test]
    fn the_file_is_six_numbers_and_anything_else_is_no_look() {
        assert_eq!(parse("15 47 78 143 212 255\n"), Some([15, 47, 78, 143, 212, 255]));
        for bad in ["", "1 2 3", "1 2 3 4 5 256", "1 2 3 4 5 6 7", "a b c d e f"] { assert_eq!(parse(bad), None, "{bad}"); }
        let dir = std::env::temp_dir().join(format!("winrust-wallpaper-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(write_in(Some(&dir), [1, 2, 3, 4, 5, 6]).unwrap() && !write_in(Some(&dir), [1, 2, 3, 4, 5, 6]).unwrap());
        assert_eq!(std::fs::read_to_string(dir.join(FILE)).unwrap(), "1 2 3 4 5 6\n");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn colours_survive_the_way_there_and_back() {
        for c in [[15u8, 47, 78], [200, 32, 44], [7, 7, 7], [255, 255, 255], [120, 240, 225]] {
            let (h, s, l) = hsl(c);
            assert!(bytes(h, s, l).iter().zip(c).all(|(a, b)| a.abs_diff(b) <= 1), "{c:?}");
        }
        assert_eq!(derive([46, 47, 50, 255, 255, 255]).main[0], WHITE);
    }
}
