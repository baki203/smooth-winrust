//! Colour to opacity: which see-through colour on the glass's tint gives this opaque pixel. Pure, tested.
//! Pixels are 0xAARRGGBB with the colours already multiplied by the opacity, as Windows composes them.

/// The tables for one tint, given as 0x00BBGGRR.
pub(super) struct Unmix {
    key: u32, // 0x00RRGGBB
    cover: [[u8; 256]; 3], // per channel (blue first): how opaque the pixel must at least be for this value
    rest: [[u8; 256]; 3],  // per channel: the tint left over at an opacity
}

impl Unmix {
    pub(super) fn new(tint: u32) -> Unmix {
        let t = [tint >> 16 & 255, tint >> 8 & 255, tint & 255];
        let mut u = Unmix { key: t[2] << 16 | t[1] << 8 | t[0], cover: [[0; 256]; 3], rest: [[0; 256]; 3] };
        for (ch, &k) in t.iter().enumerate() {
            for v in 0..256u32 {
                let far = if v > k { ((v - k) * 255).div_ceil(255 - k) } else if v < k { ((k - v) * 255).div_ceil(k) } else { 0 };
                u.cover[ch][v as usize] = far as u8;
                u.rest[ch][v as usize] = (((255 - v) * k + 127) / 255) as u8;
            }
        }
        u
    }

    /// The see-through pixel for the opaque `p`.
    #[inline]
    pub(super) fn pixel(&self, p: u32) -> u32 {
        let p = p & 0x00FF_FFFF;
        if p == self.key {
            return 0;
        }
        let v = [p & 255, p >> 8 & 255, p >> 16 & 255];
        let a = self.cover[0][v[0] as usize].max(self.cover[1][v[1] as usize]).max(self.cover[2][v[2] as usize]) as u32;
        let ch = |i: usize| v[i].saturating_sub(self.rest[i][a as usize] as u32).min(a);
        a << 24 | ch(2) << 16 | ch(1) << 8 | ch(0)
    }

    /// Every pixel of `row`. Most of a window is one colour next to the same: eight of them are looked at together.
    pub(super) fn row(&self, row: &mut [u32]) {
        const RGB: u32 = 0x00FF_FFFF;
        let mut last = (self.key, 0u32);
        let mut parts = row.chunks_exact_mut(8);
        for eight in &mut parts {
            if eight.iter().fold(0, |d, p| d | (*p & RGB ^ last.0)) == 0 {
                eight.fill(last.1);
                continue;
            }
            for p in eight {
                let c = *p & RGB;
                if c != last.0 { last = (c, self.pixel(c)); }
                *p = last.1;
            }
        }
        for p in parts.into_remainder() { *p = self.pixel(*p); }
    }
}

/// `top` over `under`.
#[inline]
pub(super) fn over(top: u32, under: u32) -> u32 {
    let gap = 255 - (top >> 24);
    if gap == 0 || under == 0 {
        return top;
    }
    let ch = |s: u32| ((top >> s & 255) + ((under >> s & 255) * gap + 127) / 255).min(255) << s;
    ch(24) | ch(16) | ch(8) | ch(0)
}

/// A colour (0x00BBGGRR) at opacity `a` (0..=255) as a pixel.
#[inline]
pub(super) fn tinted(c: u32, a: u32) -> u32 {
    let m = |v: u32| (v * a + 127) / 255;
    a << 24 | m(c & 255) << 16 | m(c >> 8 & 255) << 8 | m(c >> 16 & 255)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::style::{Tone, VARIANTS, over as flat, rgb};

    fn swap(c: u32) -> u32 {
        (c & 255) << 16 | (c & 0xFF00) | c >> 16 & 255
    }

    #[test]
    fn the_tint_is_clear_and_full_colours_stay() {
        let u = Unmix::new(rgb(46, 47, 50));
        assert_eq!(u.pixel(0xFF2E_2F32), 0);
        assert_eq!(u.pixel(0x00FF_FFFF), 0xFFFF_FFFF);
        assert_eq!(u.pixel(0), 0xFF00_0000);
    }

    #[test]
    fn every_pixel_gives_the_same_picture_on_the_tint_and_never_more_light_than_opacity() {
        for v in &VARIANTS {
            let t = v.tint().0;
            let u = Unmix::new(t);
            for p in (0..0x0100_0000u32).step_by(4099) {
                let q = u.pixel(p);
                let a = q >> 24;
                for s in [0, 8, 16] {
                    assert!((q >> s & 255) <= a, "{q:08x}");
                    let back = (q >> s & 255) + ((swap(t) >> s & 255) * (255 - a) + 127) / 255;
                    assert!(back.abs_diff(p >> s & 255) <= 1, "{}: {p:06x} came back as {back}", v.name);
                }
            }
        }
    }

    #[test]
    fn a_light_tone_comes_back_with_its_own_opacity() {
        let t = rgb(46, 47, 50);
        let u = Unmix::new(t);
        for a in [0.08f32, 0.14, 0.5] {
            let q = u.pixel(swap(flat(t, Tone(rgb(255, 255, 255), a))));
            assert!((q >> 24).abs_diff((a * 255.0) as u32) <= 2, "{a}: {q:08x}");
        }
    }

    #[test]
    fn layers_add_up() {
        assert_eq!(over(0xFF11_2233, 0xFFFF_FFFF), 0xFF11_2233);
        assert_eq!(over(0, 0x8040_4040), 0x8040_4040);
        assert_eq!(over(tinted(rgb(255, 255, 255), 128), 0xFF00_0000), 0xFF80_8080);
    }
}
