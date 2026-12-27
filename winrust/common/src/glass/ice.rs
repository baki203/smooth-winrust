//! What lies on the bare glass and under everything painted: ice flowers in the corners and a fine grain. Both stand
//! still, are made once for the look that has them and are given back with it.
use super::unmix::{over, tinted};
use crate::style::{Variant, rgb};
use std::sync::{Arc, Mutex};

const SIDE: usize = 300; // the stored corner, one byte (0..=31) a pixel; drawn at 520 px by reports/glas/eis.py
const TILE: usize = 128;
const FROST: u32 = rgb(236, 247, 255);

#[derive(Default)]
pub(super) struct Kept {
    corners: Vec<Arc<Corner>>, // of a window and of a menu
    grain: Option<Arc<Vec<i8>>>,
}

struct Corner { side: usize, alpha: Vec<u8> }

static KEPT: Mutex<Kept> = Mutex::new(Kept { corners: Vec::new(), grain: None });

/// The layer of one window: its size in pixels and whether it is a small one (menu, dialog).
pub(super) struct Layer { corner: Option<Arc<Corner>>, grain: Option<Arc<Vec<i8>>>, amount: i32, w: i32, h: i32 }

impl Layer {
    pub(super) fn new(v: &Variant, w: i32, h: i32, scale: f32, small: bool) -> Layer {
        let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
        let corner = (v.ice[small as usize] > 0.0).then(|| {
            let side = (if small { 150.0 } else { 300.0 } * scale) as usize;
            if let Some(c) = kept.corners.iter().find(|c| c.side == side) {
                return c.clone();
            }
            let c = Arc::new(corner(side, v.ice[small as usize]));
            if kept.corners.len() > 3 { kept.corners.clear(); } // the scales of a few screens
            kept.corners.push(c.clone());
            c
        });
        if corner.is_none() && v.ice[0] == 0.0 { kept.corners = Vec::new(); }
        let grain = if v.grain > 0.0 { Some(kept.grain.get_or_insert_with(|| Arc::new(grain())).clone()) } else { kept.grain = None; None };
        Layer { corner, grain, amount: (v.grain * 256.0) as i32, w, h }
    }

    /// Nothing lies on the glass in row `y`.
    pub(super) fn bare(&self, y: i32) -> bool {
        self.grain.is_none() && self.corner.as_ref().is_none_or(|c| y >= c.side as i32 && self.h - 1 - y >= c.side as i32)
    }

    /// From where to where nothing lies on the glass in any row: between the corners.
    pub(super) fn gap(&self) -> (i32, i32) {
        if self.grain.is_some() { return (0, 0); }
        let side = self.corner.as_ref().map_or(0, |c| c.side as i32);
        (side, (self.w - side).max(side))
    }

    /// The layer's pixel at (x, y) of the window.
    pub(super) fn at(&self, x: i32, y: i32) -> u32 {
        let mut p = 0;
        if let Some(c) = &self.corner {
            let (l, r, t, b) = (x, self.w - 1 - x, y, self.h - 1 - y);
            for (cx, cy) in [(l, t), (r, t), (l, b), (r, b)] {
                if cx >= 0 && cy >= 0 && (cx as usize) < c.side && (cy as usize) < c.side {
                    p = over(tinted(FROST, c.alpha[cy as usize * c.side + cx as usize] as u32), p);
                }
            }
        }
        if let Some(g) = &self.grain {
            let n = g[(y as usize % TILE) * TILE + x as usize % TILE] as i32 * self.amount / 256;
            p = over(p, tinted(if n > 0 { 0x00FF_FFFF } else { 0 }, n.unsigned_abs()));
        }
        p
    }
}

fn stored() -> Vec<u8> {
    miniz_oxide::inflate::decompress_to_vec_zlib(include_bytes!("ice.bin")).unwrap_or_default()
}

fn corner(side: usize, strength: f32) -> Corner {
    let src = stored();
    let mut alpha = vec![0; side * side];
    if src.len() == SIDE * SIDE {
        let step = SIDE as f32 / side.max(1) as f32;
        // the mean of the stored pixels a new one covers, or between four when it is larger
        for (y, row) in alpha.chunks_exact_mut(side).enumerate() {
            for (x, out) in row.iter_mut().enumerate() {
                let (fx, fy) = ((x as f32 + 0.5) * step - 0.5, (y as f32 + 0.5) * step - 0.5);
                let mut sum = 0.0;
                let spread = if step > 1.5 { step / 4.0 } else { 0.0 };
                for (ox, oy) in [(-spread, -spread), (spread, -spread), (-spread, spread), (spread, spread)] {
                    sum += between(&src, fx + ox, fy + oy);
                }
                *out = (sum / 4.0 * 255.0 / 31.0 * strength + 0.5) as u8;
            }
        }
    }
    Corner { side, alpha }
}

fn between(src: &[u8], x: f32, y: f32) -> f32 {
    let top = (SIDE - 1) as f32;
    let (x, y) = (x.clamp(0.0, top), y.clamp(0.0, top));
    let (x0, y0) = (x as usize, y as usize);
    let (x1, y1, fx, fy) = ((x0 + 1).min(SIDE - 1), (y0 + 1).min(SIDE - 1), x - x0 as f32, y - y0 as f32);
    let at = |x: usize, y: usize| src[y * SIDE + x] as f32;
    (at(x0, y0) * (1.0 - fx) + at(x1, y0) * fx) * (1.0 - fy) + (at(x0, y1) * (1.0 - fx) + at(x1, y1) * fx) * fy
}

/// Soft noise, most of it near nothing: the lighter and darker specks of ground glass.
fn grain() -> Vec<i8> {
    let mut s = 0x9E37_79B9u32;
    let mut next = || { s ^= s << 13; s ^= s >> 17; s ^= s << 5; (s >> 24) as i32 - 128 };
    (0..TILE * TILE).map(|_| ((next() + next() + next()) * 26 / 128) as i8).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::style::VARIANTS;

    fn look(name: &str) -> &'static Variant {
        VARIANTS.iter().find(|v| v.name == name).unwrap()
    }

    #[test]
    fn the_ice_grows_from_all_four_corners_and_leaves_the_middle_clear() {
        let l = Layer::new(look("weihnacht"), 1000, 700, 1.0, false);
        assert!(!l.bare(5) && l.bare(350) && !l.bare(699));
        for (x, y) in [(3, 3), (996, 3), (3, 696), (996, 696)] { assert!(l.at(x, y) >> 24 > 60, "{x},{y}: {:08x}", l.at(x, y)); }
        assert_eq!(l.at(3, 3), l.at(996, 696), "mirrored");
        assert_eq!(l.at(500, 350), 0);
        let (from, to) = l.gap();
        assert!((from..to).all(|x| l.at(x, 5) == 0) && l.at(from - 9, 5) | l.at(3, 3) != 0 && (from, to) == (300, 700));
        assert!(Layer::new(look("vereist"), 288, 312, 1.0, true).corner.unwrap().side == 150);
        // the next look has none: nothing is kept
        let l = Layer::new(look("dunkel"), 1000, 700, 1.0, false);
        assert!(l.bare(5) && l.at(3, 3) == 0);
    }

    #[test]
    fn grain_is_faint_and_even() {
        let l = Layer::new(look("rauch"), 400, 400, 1.0, false);
        let (mut sum, mut most) = (0i64, 0);
        for y in 0..128 { for x in 0..128 {
            let p = l.at(x, y);
            most = most.max(p >> 24);
            sum += if p & 255 > 0 { (p >> 24) as i64 } else { -((p >> 24) as i64) };
        } }
        assert!(most > 4 && most < 48, "{most}");
        assert!((sum / (128 * 128)).abs() <= 1);
    }
}
