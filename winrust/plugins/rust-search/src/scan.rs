//! Finds an ASCII needle in the block that holds every name, 32 bytes at a time and without regard to case.

/// Letters from common to rare in file names; everything not listed is rarer still.
const COMMON: &[u8] = b"etaoinsrcldpmu.gfhb_-yvw01k2x3s456789jqz ";

fn rarity(b: u8) -> usize { COMMON.iter().position(|c| *c == b).unwrap_or(COMMON.len()) }

/// A lowercase ASCII text and the two places in it that sort out most of the block.
pub(crate) struct Needle<'a> {
    text: &'a [u8],
    a: usize,
    b: usize,
}

impl<'a> Needle<'a> {
    pub(crate) fn new(text: &'a str) -> Self {
        let text = text.as_bytes();
        debug_assert!(!text.is_empty() && text.is_ascii());
        let a = (0..text.len()).max_by_key(|&i| rarity(text[i])).unwrap_or(0);
        let b = (0..text.len()).filter(|&i| i != a).max_by_key(|&i| rarity(text[i])).unwrap_or(a);
        Self { text, a: a.min(b), b: a.max(b) }
    }

    fn at(&self, hay: &[u8], i: usize) -> bool {
        hay.get(i..i + self.text.len()).is_some_and(|h| h.eq_ignore_ascii_case(self.text))
    }

    /// Calls `hit` with every place the needle starts at, in ascending order. `hit` returns the place to go on from.
    pub(crate) fn each(&self, hay: &[u8], mut hit: impl FnMut(usize) -> usize) {
        #[cfg(target_arch = "x86_64")]
        if std::arch::is_x86_feature_detected!("avx2") {
            // SAFETY: the processor has AVX2.
            return unsafe { self.each_avx2(hay, &mut hit) };
        }
        self.each_plain(hay, 0, 0, &mut hit);
    }

    fn each_plain(&self, hay: &[u8], mut i: usize, from: usize, hit: &mut impl FnMut(usize) -> usize) {
        i = i.max(from).min(hay.len());
        while i + self.text.len() <= hay.len() {
            i = if self.at(hay, i) { hit(i).max(i + 1).min(hay.len()) } else { i + 1 };
        }
    }

    #[cfg(target_arch = "x86_64")]
    #[target_feature(enable = "avx2")]
    unsafe fn each_avx2(&self, hay: &[u8], hit: &mut impl FnMut(usize) -> usize) {
        use std::arch::x86_64::*;
        // a letter with bit 0x20 set is lowercase; for other signs the bit has to stay as it is
        let fold = |c: u8| _mm256_set1_epi8(if c.is_ascii_lowercase() { 0x20 } else { 0 });
        let (ca, cb) = (self.text[self.a], self.text[self.b]);
        let (fa, fb, va, vb) = (fold(ca), fold(cb), _mm256_set1_epi8(ca as i8), _mm256_set1_epi8(cb as i8));
        let (mut i, mut from) = (0, 0);
        // the later of the two reads ends inside the block
        while i + self.b + 32 <= hay.len() {
            // SAFETY: a <= b, and i + b + 32 is inside `hay`.
            let (x, y) = unsafe { (_mm256_loadu_si256(hay.as_ptr().add(i + self.a).cast()), _mm256_loadu_si256(hay.as_ptr().add(i + self.b).cast())) };
            let both = _mm256_and_si256(_mm256_cmpeq_epi8(_mm256_or_si256(x, fa), va), _mm256_cmpeq_epi8(_mm256_or_si256(y, fb), vb));
            let mut m = _mm256_movemask_epi8(both) as u32;
            while m != 0 {
                let at = i + m.trailing_zeros() as usize;
                m &= m - 1;
                if at >= from && self.at(hay, at) { from = hit(at); }
            }
            i += 32;
        }
        self.each_plain(hay, i, from, hit);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_what_a_plain_search_finds() {
        let mut seed = 9u64;
        let mut rnd = move |n: usize| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed % n as u64) as usize };
        let signs = b"aAbB.@`[{_~\x00 9xX\xC3\xA4";
        for len in [0, 1, 5, 31, 32, 33, 64, 200, 1000] {
            for _ in 0..60 {
                let hay: Vec<u8> = (0..len).map(|_| signs[rnd(signs.len())]).collect();
                let needle: String = (0..1 + rnd(4)).map(|_| (signs[rnd(16)] as char).to_ascii_lowercase()).collect();
                let mut got = vec![];
                Needle::new(&needle).each(&hay, |i| { got.push(i); i + 1 });
                let want: Vec<usize> = (0..len).filter(|&i| hay[i..].len() >= needle.len() && hay[i..i + needle.len()].eq_ignore_ascii_case(needle.as_bytes())).collect();
                assert_eq!(got, want, "{needle:?} in {hay:?}");
            }
        }
    }

    #[test]
    fn goes_on_where_it_is_told_to() {
        let hay = [b'a'; 100];
        let mut got = vec![];
        Needle::new("a").each(&hay, |i| { got.push(i); i + 40 });
        assert_eq!(got, [0, 40, 80]);
        let mut n = 0;
        Needle::new("a").each(&hay, |_| { n += 1; usize::MAX }); // far beyond the end: over, not around again
        Needle::new("a").each(&hay[..9], |_| { n += 1; usize::MAX });
        assert_eq!(n, 2);
    }
}
