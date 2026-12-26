//! The looks of the Glass style: every colour of the glass is in this table and nowhere else. The chosen one is the first
//! line of %ProgramData%\WinRust\glass.txt (a bare name); Oxid's `name=value` settings follow it. Other programs read that line.
use super::{Pal, broadcast, data_dir, rgb, storage::{read_or_missing, write_file_in}};
use super::cache::Cached;
use std::{io, path::Path};

/// A colour with its opacity (0..1).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Tone(pub u32, pub f32);

pub struct Variant {
    pub name: &'static str,
    /// Dark text on light glass.
    pub light: bool,
    /// The glass itself: its colour over the blurred desktop.
    pub glass: Tone,
    /// The desktop behind it is dimmed (below 1) or lifted (above 1) first.
    pub behind: f32,
    /// How colourful the desktop behind it is (1: as it is).
    pub color: f32,
    /// The light edge: at the top and at the bottom. In between it nearly fades out.
    pub rim: [Tone; 2],
    /// Controls and hover; what is selected; separators; an active row; the empty part of a meter.
    pub fill: Tone,
    pub pick: Tone,
    pub line: Tone,
    pub alert: Tone,
    pub track: Tone,
    pub ink: u32,
    pub dim: u32,
    /// The one important button and the text on it.
    pub main: [u32; 2],
    /// Meters and marks; graphs.
    pub meter: u32,
    pub graph: u32,
    /// State colours: amber, green, red.
    pub state: [u32; 3],
    /// Fine grain of frosted glass (0: none).
    pub grain: f32,
    /// Ice flowers in the corners (0: none): their opacity in a window and in a menu.
    pub ice: [f32; 2],
}

/// The corner radii of all of them, in logical pixels, as the Smooth taskbar has them. Buttons, fields and rows are
/// round to the full: half their height.
pub struct Round { pub window: i32, pub card: i32, pub menu: i32, pub tip: i32 }
pub const ROUND: Round = Round { window: 28, card: 24, menu: 18, tip: 11 };

const WHITE: u32 = rgb(255, 255, 255);
const NIGHT: u32 = rgb(23, 24, 26);
const AMBER: u32 = rgb(255, 208, 92);
const GREEN: u32 = rgb(91, 234, 132);
const RED: u32 = rgb(255, 107, 96);
const DEEP_RED: u32 = rgb(196, 43, 28);
const CHRISTMAS: u32 = rgb(200, 32, 44);
const ICE_BLUE: u32 = rgb(30, 160, 255);

const DARK: Variant = Variant {
    name: "dunkel", light: false, glass: Tone(rgb(46, 47, 50), 0.74), behind: 1.0, color: 1.5, rim: [Tone(WHITE, 0.26), Tone(WHITE, 0.2)],
    fill: Tone(WHITE, 0.08), pick: Tone(WHITE, 0.14), line: Tone(WHITE, 0.08), alert: Tone(AMBER, 0.17), track: Tone(WHITE, 0.22),
    ink: rgb(245, 246, 247), dim: rgb(195, 200, 205), main: [WHITE, NIGHT], meter: WHITE, graph: WHITE, state: [AMBER, GREEN, RED], grain: 0.0, ice: [0.0; 2],
};

/// The most see-through of all; its opacity is as low as white text stays readable on over a bright picture.
const FROSTY: Variant = Variant {
    name: "frost", glass: Tone(rgb(15, 47, 78), 0.65), color: 1.35, rim: [Tone(rgb(206, 236, 255), 0.62), Tone(rgb(170, 216, 250), 0.34)],
    fill: Tone(rgb(190, 226, 255), 0.12), pick: Tone(rgb(160, 212, 255), 0.26), alert: Tone(rgb(120, 200, 255), 0.26), dim: rgb(207, 227, 244),
    main: [ICE_BLUE, WHITE], meter: rgb(143, 212, 255), graph: rgb(169, 223, 255), state: [rgb(255, 224, 138), GREEN, RED], ..DARK
};

/// The place of the glass that follows the desktop's picture (`picture.rs`) in the table, and of the one it is made from.
pub(super) const PICTURE: usize = 14;
pub(super) const FROST: usize = 6;

/// Append new ones: programs and settings keep the place. Ask `variant_at` for a look, the last one is not fixed.
pub const VARIANTS: [Variant; 15] = [
    DARK,
    Variant { name: "klar", glass: Tone(rgb(40, 42, 46), 0.44), behind: 0.72, color: 1.8, rim: [Tone(WHITE, 0.55), Tone(WHITE, 0.42)], fill: Tone(WHITE, 0.1), pick: Tone(WHITE, 0.2), ..DARK },
    Variant {
        name: "milch", light: true, glass: Tone(rgb(246, 247, 249), 0.74), rim: [Tone(WHITE, 0.95), Tone(WHITE, 0.7)],
        fill: Tone(rgb(20, 24, 30), 0.07), pick: Tone(rgb(20, 24, 30), 0.13), line: Tone(rgb(20, 24, 30), 0.1), alert: Tone(rgb(255, 190, 60), 0.34), track: Tone(rgb(20, 24, 30), 0.16),
        ink: rgb(21, 24, 28), dim: rgb(75, 83, 92), main: [rgb(21, 24, 28), WHITE], meter: rgb(21, 24, 28), graph: rgb(21, 24, 28), state: [rgb(179, 107, 0), rgb(31, 157, 77), DEEP_RED], ..DARK
    },
    Variant {
        name: "rubin", glass: Tone(rgb(44, 12, 18), 0.76), rim: [Tone(rgb(255, 190, 190), 0.38), Tone(rgb(255, 150, 150), 0.24)],
        fill: Tone(rgb(255, 130, 130), 0.11), pick: Tone(rgb(255, 95, 95), 0.26), alert: Tone(rgb(255, 95, 80), 0.24), dim: rgb(224, 188, 188),
        main: [rgb(255, 77, 74), WHITE], meter: rgb(255, 107, 99), graph: rgb(255, 138, 128), state: [rgb(255, 143, 107), GREEN, RED], ..DARK
    },
    Variant {
        name: "lagune", glass: Tone(rgb(6, 34, 42), 0.76), rim: [Tone(rgb(170, 255, 240), 0.36), Tone(rgb(120, 230, 220), 0.22)],
        fill: Tone(rgb(120, 240, 225), 0.1), pick: Tone(rgb(70, 225, 205), 0.24), alert: Tone(rgb(60, 225, 200), 0.2), dim: rgb(177, 210, 210),
        main: [rgb(47, 224, 196), rgb(4, 33, 31)], meter: rgb(70, 230, 205), graph: rgb(111, 240, 220), state: [rgb(127, 240, 214), GREEN, RED], ..DARK
    },
    Variant { name: "schwarz", glass: Tone(rgb(8, 9, 11), 0.9), rim: [Tone(WHITE, 0.2), Tone(WHITE, 0.1)], fill: Tone(WHITE, 0.07), pick: Tone(WHITE, 0.13), dim: rgb(169, 176, 184), ..DARK },
    FROSTY,
    Variant {
        name: "frostdunkel", glass: Tone(rgb(7, 27, 51), 0.7), color: 1.3, rim: [Tone(rgb(190, 226, 255), 0.5), Tone(rgb(150, 204, 246), 0.28)],
        fill: Tone(rgb(170, 214, 255), 0.1), pick: Tone(rgb(130, 196, 255), 0.24), alert: Tone(rgb(90, 180, 255), 0.24), dim: rgb(188, 212, 234),
        main: [ICE_BLUE, WHITE], meter: rgb(111, 198, 255), graph: rgb(143, 210, 255), state: [rgb(255, 217, 138), GREEN, RED], ..DARK
    },
    Variant { name: "rauch", glass: Tone(rgb(88, 90, 94), 0.56), behind: 0.62, color: 0.45, rim: [Tone(WHITE, 0.34), Tone(WHITE, 0.2)], fill: Tone(WHITE, 0.1), pick: Tone(WHITE, 0.2), dim: rgb(223, 226, 229), grain: 0.3, ..DARK },
    Variant {
        name: "amethyst", glass: Tone(rgb(34, 20, 58), 0.74), rim: [Tone(rgb(226, 205, 255), 0.42), Tone(rgb(190, 160, 255), 0.24)],
        fill: Tone(rgb(196, 164, 255), 0.12), pick: Tone(rgb(168, 126, 255), 0.3), alert: Tone(rgb(168, 126, 255), 0.28), dim: rgb(207, 192, 230),
        main: [rgb(168, 123, 255), rgb(22, 10, 44)], meter: rgb(185, 150, 255), graph: rgb(201, 173, 255), state: [rgb(224, 179, 255), GREEN, RED], ..DARK
    },
    Variant {
        name: "smaragd", glass: Tone(rgb(10, 36, 26), 0.76), rim: [Tone(rgb(190, 255, 220), 0.36), Tone(rgb(130, 235, 180), 0.2)],
        fill: Tone(rgb(140, 240, 190), 0.1), pick: Tone(rgb(80, 220, 150), 0.22), alert: Tone(rgb(80, 220, 150), 0.2), dim: rgb(184, 214, 198),
        main: [rgb(70, 224, 142), rgb(4, 33, 15)], meter: rgb(92, 240, 164), graph: rgb(125, 245, 184), state: [rgb(165, 242, 196), GREEN, RED], ..DARK
    },
    Variant {
        name: "bernstein", glass: Tone(rgb(42, 28, 14), 0.76), rim: [Tone(rgb(255, 226, 180), 0.4), Tone(rgb(255, 200, 130), 0.22)],
        fill: Tone(rgb(255, 206, 140), 0.11), pick: Tone(rgb(255, 184, 96), 0.25), alert: Tone(rgb(255, 180, 77), 0.22), dim: rgb(226, 205, 178),
        main: [rgb(255, 180, 77), rgb(42, 22, 0)], meter: rgb(255, 192, 105), graph: rgb(255, 207, 140), state: [rgb(255, 197, 107), GREEN, RED], ..DARK
    },
    Variant {
        name: "weihnacht", glass: Tone(rgb(12, 30, 52), 0.7), color: 1.25, rim: [Tone(rgb(232, 246, 255), 0.85), Tone(rgb(210, 234, 255), 0.55)],
        fill: Tone(rgb(190, 222, 250), 0.11), pick: Tone(rgb(196, 226, 252), 0.23), alert: Tone(rgb(255, 207, 107), 0.2), dim: rgb(196, 216, 234),
        main: [CHRISTMAS, WHITE], meter: rgb(255, 207, 107), graph: rgb(255, 217, 138), state: [rgb(255, 207, 107), rgb(95, 217, 138), rgb(255, 93, 93)], ice: [0.8, 0.65], ..DARK
    },
    Variant {
        name: "vereist", light: true, glass: Tone(rgb(196, 222, 242), 0.42), behind: 1.15, color: 1.2, rim: [Tone(WHITE, 1.0), Tone(WHITE, 0.8)],
        fill: Tone(WHITE, 0.28), pick: Tone(WHITE, 0.52), line: Tone(rgb(16, 40, 64), 0.14), alert: Tone(WHITE, 0.55), track: Tone(rgb(12, 34, 56), 0.16),
        ink: rgb(12, 28, 43), dim: rgb(35, 57, 78), main: [CHRISTMAS, WHITE], meter: CHRISTMAS, graph: rgb(176, 29, 40), state: [rgb(168, 98, 0), rgb(20, 128, 60), CHRISTMAS], ice: [0.8, 0.8], ..DARK
    },
    Variant { name: "hintergrund", ..FROSTY },
];

impl Variant {
    /// The one tint Windows gets for `glass` over a desktop dimmed or lifted by `behind`: Windows itself can only tint.
    pub const fn tint(&self) -> Tone {
        let Tone(c, a) = self.glass;
        let high = max3(c) as f32 * a / 255.0; // a lifted desktop asks for a colour above white: stop there
        let wanted = 1.0 - (1.0 - a) * self.behind;
        let alpha = if wanted > high { wanted } else { high };
        Tone(times(c, a / alpha), alpha)
    }

    /// The colours as the painters use them: opaque, as each tone looks on the tint. `glass::show` takes the tint out again.
    pub const fn pal(&self) -> Pal {
        let bg = self.tint().0;
        Pal { bg, line: over(bg, self.line), hover: over(bg, self.fill), active: over(bg, self.pick), accent: self.meter, text: self.ink, dim: self.dim }
    }

    /// The name the user sees.
    pub fn title(&self) -> &'static str {
        match self.name {
            "hintergrund" => crate::t!("Обои", "Wallpaper", ja: "壁紙", pt: "Papel de parede", zh: "壁纸", es: "Fondo de pantalla", de: "Hintergrund", fr: "Fond d'écran", tr: "Duvar kağıdı", tw: "桌布", ko: "배경 화면", uk: "Шпалери"),
            "klar" => crate::t!("Прозрачное стекло", "Clear glass", ja: "クリアガラス", pt: "Vidro transparente", zh: "透明玻璃", es: "Cristal claro", de: "Klarglas", fr: "Verre clair", tr: "Şeffaf cam", tw: "透明玻璃", ko: "투명 유리", uk: "Прозоре скло"),
            "milch" => crate::t!("Молочное стекло", "Milk glass", ja: "乳白ガラス", pt: "Vidro leitoso", zh: "乳白玻璃", es: "Cristal opalino", de: "Milchglas", fr: "Verre opalin", tr: "Süt camı", tw: "乳白玻璃", ko: "우유 유리", uk: "Молочне скло"),
            "rubin" => crate::t!("Рубин", "Ruby", ja: "ルビー", pt: "Rubi", zh: "红宝石", es: "Rubí", de: "Rubin", fr: "Rubis", tr: "Yakut", tw: "紅寶石", ko: "루비", uk: "Рубін"),
            "lagune" => crate::t!("Лагуна", "Lagoon", ja: "ラグーン", pt: "Lagoa", zh: "泻湖", es: "Laguna", de: "Lagune", fr: "Lagon", tr: "Lagün", tw: "潟湖", ko: "라군", uk: "Лагуна"),
            "schwarz" => crate::t!("Чёрное стекло", "Deep black", ja: "漆黒", pt: "Preto profundo", zh: "深黑", es: "Negro profundo", de: "Tiefschwarz", fr: "Noir profond", tr: "Koyu siyah", tw: "深黑", ko: "딥 블랙", uk: "Глибокий чорний"),
            "frost" => crate::t!("Иней", "Frost", ja: "フロスト", pt: "Geada", zh: "霜", es: "Escarcha", de: "Frost", fr: "Givre", tr: "Kırağı", tw: "霜", ko: "서리", uk: "Іній"),
            "frostdunkel" => crate::t!("Тёмный иней", "Dark frost", ja: "ダークフロスト", pt: "Geada escura", zh: "深色霜", es: "Escarcha oscura", de: "Frost dunkel", fr: "Givre sombre", tr: "Koyu kırağı", tw: "深色霜", ko: "어두운 서리", uk: "Темний іній"),
            "rauch" => crate::t!("Дымчатое стекло", "Smoked glass", ja: "スモークガラス", pt: "Vidro fumê", zh: "烟熏玻璃", es: "Cristal ahumado", de: "Rauchglas", fr: "Verre fumé", tr: "Füme cam", tw: "煙燻玻璃", ko: "스모크 유리", uk: "Димчасте скло"),
            "amethyst" => crate::t!("Аметист", "Amethyst", ja: "アメジスト", pt: "Ametista", zh: "紫水晶", es: "Amatista", de: "Amethyst", fr: "Améthyste", tr: "Ametist", tw: "紫水晶", ko: "자수정", uk: "Аметист"),
            "smaragd" => crate::t!("Изумруд", "Emerald", ja: "エメラルド", pt: "Esmeralda", zh: "祖母绿", es: "Esmeralda", de: "Smaragd", fr: "Émeraude", tr: "Zümrüt", tw: "祖母綠", ko: "에메랄드", uk: "Смарагд"),
            "bernstein" => crate::t!("Янтарь", "Amber", ja: "琥珀", pt: "Âmbar", zh: "琥珀", es: "Ámbar", de: "Bernstein", fr: "Ambre", tr: "Kehribar", tw: "琥珀", ko: "호박", uk: "Бурштин"),
            "weihnacht" => crate::t!("Рождественский иней", "Christmas frost", ja: "クリスマスフロスト", pt: "Geada de Natal", zh: "圣诞霜", es: "Escarcha navideña", de: "Weihnachtsfrost", fr: "Givre de Noël", tr: "Noel kırağısı", tw: "聖誕霜", ko: "크리스마스 서리", uk: "Різдвяний іній"),
            "vereist" => crate::t!("Лёд", "Iced", ja: "氷結", pt: "Congelado", zh: "冰封", es: "Helado", de: "Vereist", fr: "Glacé", tr: "Buzlu", tw: "冰封", ko: "얼음", uk: "Крига"),
            _ => crate::t!("Тёмное стекло", "Dark glass", ja: "ダークガラス", pt: "Vidro escuro", zh: "深色玻璃", es: "Cristal oscuro", de: "Dunkelglas", fr: "Verre sombre", tr: "Koyu cam", tw: "深色玻璃", ko: "어두운 유리", uk: "Темне скло"),
        }
    }
}

const fn max3(c: u32) -> u32 {
    let (r, g, b) = (c & 255, c >> 8 & 255, c >> 16 & 255);
    let rg = if r > g { r } else { g };
    if rg > b { rg } else { b }
}

const fn times(c: u32, k: f32) -> u32 {
    const fn one(v: u32, k: f32) -> u32 {
        let v = v as f32 * k + 0.5;
        if v > 255.0 { 255 } else { v as u32 }
    }
    one(c & 255, k) | one(c >> 8 & 255, k) << 8 | one(c >> 16 & 255, k) << 16
}

/// `t` on the opaque colour `bg`.
pub const fn over(bg: u32, t: Tone) -> u32 {
    const fn one(b: u32, c: u32, a: f32) -> u32 {
        (b as f32 + (c as f32 - b as f32) * a + 0.5) as u32
    }
    let Tone(c, a) = t;
    one(bg & 255, c & 255, a) | one(bg >> 8 & 255, c >> 8 & 255, a) << 8 | one(bg >> 16 & 255, c >> 16 & 255, a) << 16
}

pub(super) static PICKED: Cached<usize> = Cached::new("glass.txt", 0);

/// The name on the first line of glass.txt, as a place in `VARIANTS`: 0 for anything else.
pub(super) fn parse_variant(text: &str) -> usize {
    let first = text.trim_start_matches('\u{FEFF}').lines().next().unwrap_or("").trim();
    VARIANTS.iter().position(|v| v.name.eq_ignore_ascii_case(first)).unwrap_or(0)
}

/// `text` of glass.txt with `name` on its first line; every other line is Oxid's and stays.
pub(super) fn with_variant(text: &str, name: &str) -> String {
    let rest: String = text.lines().filter(|l| l.contains('=')).map(|l| format!("{l}\n")).collect();
    format!("{name}\n{rest}")
}

/// Oxid's settings `oxid` for glass.txt, which now holds `text`: the first line stays when it names a glass.
pub(super) fn keep_variant(text: &str, oxid: &str) -> String {
    match text.lines().next().map(str::trim) {
        Some(first) if VARIANTS.iter().any(|v| v.name == first) => format!("{first}\n{oxid}"),
        _ => oxid.to_string(),
    }
}

/// The place of the chosen glass in `VARIANTS`. WINRUST_GLASS picks one for this process only, like WINRUST_STYLE.
pub fn variant_index() -> usize {
    static ENV: std::sync::OnceLock<Option<usize>> = std::sync::OnceLock::new();
    ENV.get_or_init(|| std::env::var("WINRUST_GLASS").ok().map(|v| parse_variant(&v))).unwrap_or_else(|| PICKED.get(|t| parse_variant(t.unwrap_or_default())).min(VARIANTS.len() - 1))
}

pub fn variant() -> &'static Variant {
    variant_at(variant_index())
}

/// The look at place `i` as it is now.
pub fn variant_at(i: usize) -> &'static Variant {
    if i == PICTURE { super::picture::look().0 } else { &VARIANTS[i % VARIANTS.len()] }
}

/// The places in the order the user sees them: the one that follows the desktop's picture first.
pub fn variants() -> impl Iterator<Item = usize> {
    std::iter::once(PICTURE).chain(0..VARIANTS.len() - 1)
}

/// The palette of a glass, for `pal()` and pictures of it.
pub fn variant_pal(i: usize) -> &'static Pal {
    if i == PICTURE { super::picture::look().1 } else { fixed_pal(i) }
}

pub(super) fn fixed_pal(i: usize) -> &'static Pal {
    static ALL: [Pal; VARIANTS.len()] = {
        let (mut all, mut i) = ([VARIANTS[0].pal(); VARIANTS.len()], 0);
        while i < VARIANTS.len() {
            all[i] = VARIANTS[i].pal();
            i += 1;
        }
        all
    };
    &ALL[i % ALL.len()]
}

pub(super) fn set_variant_in(dir: Option<&Path>, i: usize) -> io::Result<()> {
    let old = match dir {
        Some(d) => read_or_missing(&d.join("glass.txt"))?, // unreadable: leave it alone rather than lose Oxid's settings
        None => String::new(),
    };
    write_file_in(dir, "glass.txt", &with_variant(&old, VARIANTS[i].name))
}

/// Writes the choice and tells the other WinRust windows.
pub fn try_set_variant(i: usize) -> io::Result<()> {
    set_variant_in(data_dir().as_deref(), i)?;
    PICKED.store(i);
    super::invalidate_glass();
    broadcast();
    Ok(())
}

/// The one important button and the text on it: its own pair in Glass, the accent elsewhere.
pub fn main_button() -> (u32, u32) {
    if super::frosted() { variant().main.into() } else { (super::pal().accent, super::on_accent()) }
}

/// A tone of the glass as an opaque colour for the painters; `t` picks it. Other styles get `other`.
pub fn tone(t: fn(&Variant) -> Tone, other: u32) -> u32 {
    if super::frosted() { over(super::pal().bg, t(variant())) } else { other }
}

/// Amber, green or red (0, 1, 2) of the glass, `other` elsewhere.
pub fn state(i: usize, other: u32) -> u32 {
    if super::frosted() { variant().state[i] } else { other }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::style::mix;

    fn luma(c: u32) -> f32 {
        let ch = |v: u32| { let v = (v & 255) as f32 / 255.0; if v <= 0.040_45 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } };
        0.2126 * ch(c) + 0.7152 * ch(c >> 8) + 0.0722 * ch(c >> 16)
    }
    fn contrast(a: u32, b: u32) -> f32 {
        let (a, b) = (luma(a), luma(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn the_first_line_names_the_glass_and_oxids_lines_stay() {
        for (i, v) in VARIANTS.iter().enumerate() {
            assert!(v.name.bytes().all(|b| b.is_ascii_lowercase()));
            assert_eq!(parse_variant(&with_variant("", v.name)), i);
        }
        let names: Vec<_> = VARIANTS.iter().map(|v| v.name).collect();
        assert_eq!(names, ["dunkel", "klar", "milch", "rubin", "lagune", "schwarz", "frost", "frostdunkel", "rauch", "amethyst", "smaragd", "bernstein", "weihnacht", "vereist", "hintergrund"]);
        assert_eq!((VARIANTS[PICTURE].name, VARIANTS[FROST].name, variants().next()), ("hintergrund", "frost", Some(PICTURE)));
        assert_eq!((parse_variant("tint=20\n"), parse_variant(""), parse_variant("neon")), (0, 0, 0));
        let oxid = "liquid=1\ntint=20\n";
        assert_eq!(with_variant(oxid, "frost"), "frost\nliquid=1\ntint=20\n");
        assert_eq!(with_variant("rubin\nliquid=1\n", "frost"), "frost\nliquid=1\n");
        assert_eq!(keep_variant("frost\nliquid=1\n", "liquid=0\n"), "frost\nliquid=0\n");
        assert_eq!(keep_variant("liquid=1\n", "liquid=0\n"), "liquid=0\n");
    }

    #[test]
    fn a_dimmed_desktop_becomes_one_tint_with_the_same_result() {
        for v in &VARIANTS {
            let (Tone(c, a), Tone(t, ta)) = (v.glass, v.tint());
            assert!((0.0..=1.0).contains(&ta));
            for behind in [20.0f32, 90.0, 200.0] {
                let want = |s: u32| (c >> s & 255) as f32 * a + (1.0 - a) * v.behind * behind;
                let got = |s: u32| (t >> s & 255) as f32 * ta + (1.0 - ta) * behind;
                if v.behind <= 1.0 {
                    for s in [0, 8, 16] { assert!((want(s) - got(s)).abs() < 1.5, "{}: {} {}", v.name, want(s), got(s)); }
                }
            }
        }
    }

    #[test]
    fn text_is_readable_on_every_glass_without_the_desktop() {
        for v in &VARIANTS {
            let p = v.pal();
            assert!(contrast(p.text, p.bg) >= 7.0 && contrast(p.text, p.active) >= 4.5, "{}", v.name);
            assert!(contrast(p.dim, p.bg) >= 4.5 && contrast(p.dim, p.active) >= 4.0, "{} dim {} {}", v.name, contrast(p.dim, p.bg), contrast(p.dim, p.active));
            assert!(contrast(v.main[0], v.main[1]) >= 2.7, "{} button", v.name); // white on the ice blue the user picked
            assert_eq!(v.light, luma(p.bg) > 0.4, "{}", v.name);
            assert_eq!(v.light, matches!(v.name, "milch" | "vereist"));
        }
        assert_eq!(over(rgb(46, 47, 50), Tone(WHITE, 0.0)), mix(rgb(46, 47, 50), WHITE, 0.0));
    }

    #[test]
    fn choosing_a_glass_keeps_the_oxid_settings_on_disk() {
        let dir = std::env::temp_dir().join(format!("winrust-variant-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        set_variant_in(Some(&dir), 6).unwrap();
        assert_eq!(std::fs::read_to_string(dir.join("glass.txt")).unwrap(), "frost\n");
        std::fs::write(dir.join("glass.txt"), "frost\ntint=20\nfont=1\n").unwrap();
        set_variant_in(Some(&dir), 3).unwrap();
        let text = std::fs::read_to_string(dir.join("glass.txt")).unwrap();
        std::fs::write(dir.join("glass.txt"), b"\xff\xfel\0").unwrap(); // UTF-16
        let unreadable = set_variant_in(Some(&dir), 3).is_err();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(text, "rubin\ntint=20\nfont=1\n");
        assert!(unreadable);
    }
}
