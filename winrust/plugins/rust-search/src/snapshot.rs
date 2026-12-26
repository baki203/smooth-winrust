//! The index as a file, so that a start need not read the whole disk again.
use super::*;

const MAGIC: &[u8; 8] = b"RSIDX002";
const HEADER: usize = 8 + 6 * 8;

impl Index {
    pub(crate) fn snapshot_len(&self) -> usize { HEADER + self.ents.len() * 8 + self.off.len() * 4 + self.arena.len() }

    /// Snapshot file: header, then the slots, the ends of the names, the names. `jid`/`usn` = the journal position the
    /// snapshot is consistent with, so a later run can replay only what changed since.
    pub(crate) fn write_to(&self, w: &mut impl Write, jid: u64, usn: i64) -> io::Result<()> {
        w.write_all(MAGIC)?;
        for v in [jid, usn as u64, self.ents.len() as u64, self.arena.len() as u64, self.live as u64, self.names() as u64] {
            w.write_all(&v.to_le_bytes())?;
        }
        for e in &self.ents {
            w.write_all(&e.parent.to_le_bytes())?;
            w.write_all(&e.name.to_le_bytes())?;
        }
        for o in &self.off { w.write_all(&o.to_le_bytes())?; }
        w.write_all(&self.arena)
    }

    /// Inverse of write_to. None for anything that is not a fully consistent snapshot: the arena is read
    /// back through `from_utf8_unchecked`, so all of it is checked here.
    pub(crate) fn read_from(b: &[u8]) -> Option<(Index, u64, i64)> {
        if b.len() < HEADER || &b[..8] != MAGIC { return None; }
        let num = |i: usize| u64::from_le_bytes(b[8 + i * 8..16 + i * 8].try_into().unwrap());
        let [jid, usn, n_ents, arena_len, live, names] = [0, 1, 2, 3, 4, 5].map(num);
        if n_ents > MAX_REC as u64 || arena_len > u64::from(u32::MAX) || names > arena_len
            || b.len() as u64 != HEADER as u64 + n_ents * 8 + (names + 1) * 4 + arena_len {
            return None;
        }
        let (slots, rest) = b[HEADER..].split_at(n_ents as usize * 8);
        let (ends, text) = rest.split_at((names as usize + 1) * 4);
        let text = std::str::from_utf8(text).ok()?;
        let off: Vec<u32> = ends.as_chunks::<4>().0.iter().map(|c| u32::from_le_bytes(*c)).collect();
        if off[0] != 0 || off[names as usize] as usize != text.len() || !off.is_sorted_by(|a, b| a < b) || !off.iter().all(|o| text.is_char_boundary(*o as usize)) {
            return None;
        }
        let (mut ents, mut count, mut seen) = (Vec::with_capacity(n_ents as usize), vec![0u32; names as usize], 0);
        for c in slots.as_chunks::<8>().0 {
            let v = u64::from_le_bytes(*c);
            let e = Ent { parent: v as u32, name: (v >> 32) as u32 };
            if e.name != NONE {
                *count.get_mut(e.name as usize)? += 1;
                seen += 1;
            }
            ents.push(e);
        }
        if seen != live { return None; }
        let garbage = count.iter().zip(off.windows(2)).filter(|(c, _)| **c == 0).map(|(_, o)| (o[1] - o[0]) as usize).sum();
        let mut idx = Index { ents, arena: text.as_bytes().to_vec(), off, live: live as usize, garbage, ..Self::default() };
        idx.odd = (0..idx.names()).any(|i| odd(idx.name(i as u32)));
        idx.list_files(count);
        Some((idx, jid, usn as i64))
    }
}
