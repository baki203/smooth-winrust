//! Tells which blocks of the name block can hold a text at all, so that a search reads almost nothing.
//!
//! Each pair of neighbouring bytes belongs to one of 1024 groups. For every group there is one bit per 2 KB block: whether a
//! pair of that group is in it. A text can only be where all of its pairs are, so a few short rows are combined with AND.
use crate::pool;

pub(crate) const BLOCK: usize = 2 << 10;
const GROUPS: usize = 1024;

#[derive(Default)]
pub(crate) struct Sieve {
    rows: Vec<u64>,
    words: usize, // of one row
    blocks: usize,
}

fn group(a: u8, b: u8) -> usize {
    let pair = u32::from(a.to_ascii_lowercase()) << 8 | u32::from(b.to_ascii_lowercase());
    (pair.wrapping_mul(0x9E37_79B1) >> 22) as usize
}

impl Sieve {
    /// Covers the whole blocks of `text`; what comes after them has to be read.
    pub(crate) fn new(text: &[u8]) -> Self {
        let blocks = text.len().saturating_sub(1) / BLOCK;
        let words = blocks.div_ceil(64);
        // 64 blocks make one word of every row, so the threads never write to the same place
        let columns = pool::map(words, |w| {
            let mut column = [0u64; GROUPS];
            for k in w * 64..(w * 64 + 64).min(blocks) {
                for p in text[k * BLOCK..=(k + 1) * BLOCK].windows(2) { column[group(p[0], p[1])] |= 1 << (k % 64); }
            }
            column
        });
        let mut rows = vec![0u64; words * GROUPS];
        for (w, column) in columns.iter().enumerate() {
            for (g, bits) in column.iter().enumerate() { rows[g * words + w] = *bits; }
        }
        Self { rows, words, blocks }
    }

    #[cfg(test)]
    pub(crate) fn bytes(&self) -> usize { self.rows.len() * 8 }

    /// The parts of a text of `len` bytes where `needle` can begin, in order.
    pub(crate) fn places(&self, needle: &[u8], len: usize) -> Vec<std::ops::Range<usize>> {
        let mut left = vec![u64::MAX; self.words];
        for p in needle.windows(2) {
            let g = group(p[0], p[1]);
            // the last pair of a block reaches one byte into the next; a longer needle can begin in one block and go on in the
            // next, so only the pairs up to there are sure to be in this one: take a block if it or the next has the pair
            let row = &self.rows[g * self.words..(g + 1) * self.words];
            for w in 0..self.words {
                let next = row.get(w + 1).copied().unwrap_or(u64::MAX);
                left[w] &= row[w] | row[w] >> 1 | next << 63;
            }
        }
        let mut out: Vec<std::ops::Range<usize>> = Vec::new();
        let mut add = |k: usize| match out.last_mut() {
            Some(r) if r.end == k * BLOCK => r.end += BLOCK,
            _ => out.push(k * BLOCK..(k + 1) * BLOCK),
        };
        for (w, bits) in left.iter().enumerate() {
            let mut bits = *bits;
            while bits != 0 {
                let k = w * 64 + bits.trailing_zeros() as usize;
                if k < self.blocks { add(k); }
                bits &= bits - 1;
            }
        }
        let rest = self.blocks * BLOCK;
        match out.last_mut() {
            Some(r) if r.end == rest => r.end = len,
            _ if rest < len => out.push(rest..len),
            _ => {}
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_place_of_a_text_is_among_the_blocks() {
        let mut seed = 3u64;
        let mut rnd = move |n: usize| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed % n as u64) as usize };
        for len in [0, 1, BLOCK, BLOCK + 1, 2 * BLOCK + 1, 200 * BLOCK + 77] {
            let text: Vec<u8> = (0..len).map(|_| b"abcdefGHIJKLMNOP.-_0123456789"[rnd(29)]).collect();
            let sieve = Sieve::new(&text);
            for _ in 0..200 {
                if len < 30 { break; }
                // near the end of a block as often as anywhere
                let at = if rnd(2) == 0 { rnd(len - 12) } else { ((rnd(len / BLOCK) + 1) * BLOCK).saturating_sub(rnd(12)).min(len - 12) };
                let needle = text[at..at + 1 + rnd(11)].to_ascii_lowercase();
                assert!(sieve.places(&needle, len).iter().any(|r| r.contains(&at)), "{at} of {len}");
            }
            let all: usize = sieve.places(b"a", len).iter().map(|r| r.len()).sum();
            assert_eq!(all, len, "one byte alone says nothing");
        }
    }

    #[test]
    fn most_blocks_are_left_out() {
        let text: Vec<u8> = (0..400_000).flat_map(|i| format!("file{}.dat", i % 1000).into_bytes()).collect();
        let sieve = Sieve::new(&text);
        let read: usize = sieve.places(b"notepad", text.len()).iter().map(|r| r.len()).sum();
        assert!(read <= 2 * BLOCK, "{read}");
    }
}
