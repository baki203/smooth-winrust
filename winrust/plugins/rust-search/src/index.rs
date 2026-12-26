use crate::{*, sieve::Sieve};
#[path = "snapshot.rs"]
mod snapshot;

/// One file: a slot per MFT record number (the low 48 bits of the FRN; the sequence number is dropped), so lookup is a plain
/// Vec index.
#[derive(Clone, Copy)]
pub(crate) struct Ent {
    pub(crate) parent: u32, // parent's record number
    pub(crate) name: u32,   // number of its name; NONE = slot unused
}
const FREE: Ent = Ent { parent: 0, name: NONE };
const NONE: u32 = u32::MAX;

/// Compact file index. A disk holds most names many times (`index.js`, `package.json`): here each is kept once, in one byte
/// block, with the list of files that have it. That needs a third less memory than a name per file, and a search reads only
/// the names there are. New names go to the end, each for its own file, until `rebuild` folds them in.
#[derive(Default)]
pub(crate) struct Index {
    pub(crate) ents: Vec<Ent>,
    pub(crate) arena: Vec<u8>,
    /// Name `i` is `arena[off[i]..off[i + 1]]`.
    off: Vec<u32>,
    /// Files with name `i` of the first `start.len() - 1` names: `post[start[i]..start[i + 1]]`, ascending. A file that is
    /// gone leaves a NONE at the end of its list.
    start: Vec<u32>,
    post: Vec<u32>,
    /// The one file of each later name, or NONE.
    tail: Vec<u32>,
    live: usize,
    pub(crate) garbage: usize, // arena bytes of names no file has any more
    sieve: Sieve,
    odd: bool,                 // a name has one of the two signs whose lowercase is an ASCII letter: K (Kelvin) and İ
}

pub(crate) const REC_MASK: u64 = (1 << 48) - 1;
pub(crate) const MAX_REC: usize = 1 << 28; // ignore absurd record numbers rather than allocating for them

fn odd(name: &str) -> bool { !name.is_ascii() && name.contains(['\u{212A}', '\u{130}']) }

fn hash(b: &[u8]) -> usize {
    let mut h = b.len() as u64;
    let mut mix = |v: u64| h = (h.rotate_left(5) ^ v).wrapping_mul(0x517C_C1B7_2722_0A95);
    let (words, rest) = b.as_chunks::<8>();
    words.iter().for_each(|w| mix(u64::from_le_bytes(*w)));
    rest.iter().for_each(|b| mix(u64::from(*b)));
    (h ^ (h >> 32)) as usize
}

impl Index {
    pub(crate) fn new() -> Self {
        Self { off: vec![0], start: vec![0], ..Self::default() }
    }

    pub(crate) fn len(&self) -> usize { self.live }

    /// How many names there are, those without a file included.
    pub(crate) fn names(&self) -> usize { self.off.len() - 1 }

    fn base(&self) -> usize { self.start.len() - 1 }

    pub(crate) fn name(&self, id: u32) -> &str {
        let i = id as usize;
        // SAFETY: the arena only ever receives bytes of a &str (or was checked when read), and `off` cuts it between names.
        unsafe { std::str::from_utf8_unchecked(&self.arena[self.off[i] as usize..self.off[i + 1] as usize]) }
    }

    /// The files that have this name.
    pub(crate) fn files(&self, id: u32) -> &[u32] {
        let i = id as usize;
        let all = if i < self.base() {
            &self.post[self.start[i] as usize..self.start[i + 1] as usize]
        } else {
            std::slice::from_ref(&self.tail[i - self.base()])
        };
        if all.last() == Some(&NONE) { &all[..all.partition_point(|r| *r != NONE)] } else { all }
    }

    pub(crate) fn insert(&mut self, frn: u64, parent: u64, name: &str) {
        let rec = (frn & REC_MASK) as usize;
        if rec >= MAX_REC || name.is_empty() || name.len() > u16::MAX as usize || self.arena.len() + name.len() > u32::MAX as usize {
            return;
        }
        if rec >= self.ents.len() {
            let more = rec + 1 - self.ents.len();
            grow(&mut self.ents, more);
            self.ents.resize(rec + 1, FREE);
        }
        let parent = (parent & REC_MASK) as u32;
        // the journal reports a new file several times, and a move keeps the name
        if self.ents[rec].name != NONE && self.name(self.ents[rec].name) == name {
            self.ents[rec].parent = parent;
            return;
        }
        self.unlink(rec);
        let id = self.names() as u32;
        grow(&mut self.arena, name.len());
        self.arena.extend_from_slice(name.as_bytes());
        grow(&mut self.off, 1);
        self.off.push(self.arena.len() as u32);
        grow(&mut self.tail, 1);
        self.tail.push(rec as u32);
        self.odd |= odd(name);
        self.ents[rec] = Ent { parent, name: id };
        self.live += 1;
        if self.tail.len() > (self.base() / 4).max(1 << 17) || (self.garbage > (2 << 20) && self.garbage > self.arena.len() / 4) {
            self.rebuild();
        }
    }

    pub(crate) fn remove(&mut self, frn: u64) {
        let rec = (frn & REC_MASK) as usize;
        if rec < self.ents.len() {
            self.unlink(rec);
            self.ents[rec] = FREE;
        }
    }

    /// Takes the file out of the list of its name.
    fn unlink(&mut self, rec: usize) {
        let id = self.ents[rec].name;
        if id == NONE { return; }
        let i = id as usize;
        if i < self.base() {
            let list = &mut self.post[self.start[i] as usize..self.start[i + 1] as usize];
            if let Ok(at) = list.binary_search(&(rec as u32)) {
                list[at..].rotate_left(1);
                list[list.len() - 1] = NONE;
            }
        } else {
            let at = i - self.base();
            self.tail[at] = NONE;
        }
        self.live -= 1;
        if self.files(id).is_empty() { self.garbage += self.name(id).len(); }
    }

    /// (parent record, name) of a live record.
    pub(crate) fn get(&self, rec: u32) -> Option<(u32, &str)> {
        self.ents.get(rec as usize).filter(|e| e.name != NONE).map(|e| (e.parent, self.name(e.name)))
    }

    /// Cuts the names into parts of about the same number of bytes.
    fn parts(&self) -> Vec<std::ops::Range<u32>> {
        let n = (self.arena.len() / (256 << 10)).max(1);
        let cut = |k: usize| self.off[..self.names()].partition_point(|o| (*o as usize) < self.arena.len() / n * k) as u32;
        (0..n).map(|k| cut(k)..if k + 1 == n { self.names() as u32 } else { cut(k + 1) }).collect()
    }

    /// What `f` gives for the names, on all cores, in parts that follow each other. `pack` closes a part on its own thread.
    pub(crate) fn each_name<T, U: Send>(&self, f: impl Fn(u32, &str) -> Option<T> + Sync, pack: impl Fn(Vec<T>) -> U + Sync) -> Vec<U> {
        let parts = self.parts();
        pool::map(parts.len(), |p| pack(parts[p].clone().filter_map(|id| f(id, self.name(id))).collect()))
    }

    /// The same for the names that contain `needle` (lowercase ASCII) in any case. Others may come too, never one too few.
    pub(crate) fn each_with<T, U: Send>(&self, needle: &str, f: impl Fn(u32, &str) -> Option<T> + Sync, pack: impl Fn(Vec<T>) -> U + Sync) -> Vec<U> {
        if needle.is_empty() || (self.odd && needle.contains(['i', 'k'])) { return self.each_name(f, pack); }
        const PART: usize = 128 << 10;
        let places = self.sieve.places(needle.as_bytes(), self.arena.len());
        let parts: Vec<_> = places.into_iter().flat_map(|r| r.clone().step_by(PART).map(move |s| s..(s + PART).min(r.end))).collect();
        // a few blocks are read before another thread is awake
        let groups = if parts.iter().map(|r| r.len()).sum::<usize>() < PART { 1 } else { parts.len().min(256) };
        let find = scan::Needle::new(needle);
        pool::map(groups, |g| {
            let mut out = Vec::new();
            for r in &parts[parts.len() * g / groups..parts.len() * (g + 1) / groups] { self.read(r, &find, needle.len(), &f, &mut out); }
            pack(out)
        })
    }

    /// Looks for `find` where it begins inside `part` of the arena.
    fn read<T>(&self, part: &std::ops::Range<usize>, find: &scan::Needle, len: usize, f: &impl Fn(u32, &str) -> Option<T>, out: &mut Vec<T>) {
        let (n, mut id) = (self.names(), usize::MAX);
        find.each(&self.arena[part.start..(part.end + len - 1).min(self.arena.len())], |at| {
            let at = (part.start + at) as u32;
            if id == usize::MAX {
                id = self.off.partition_point(|o| *o <= at) - 1;
                // the name began in the part before: if the text is in it there too, that part has told it
                let begin = self.off[id] as usize;
                let mut told = false;
                if begin < part.start {
                    find.each(&self.arena[begin..at as usize + len - 1], |_| { told = true; at as usize + len });
                }
                if told { return self.off[id + 1] as usize - part.start; }
            } else {
                // hits come in order and mostly far apart: double the step, then halve it
                let mut step = 1;
                while id + step < n && self.off[id + step] <= at { step *= 2; }
                id += self.off[id..(id + step).min(n) + 1].partition_point(|o| *o <= at) - 1;
            }
            out.extend(f(id as u32, self.name(id as u32)));
            self.off[id + 1] as usize - part.start
        });
    }

    /// Keeps each name once again and drops those without a file.
    pub(crate) fn rebuild(&mut self) {
        let n = self.names();
        let bits = (n * 2).next_power_of_two().max(16);
        let (mut table, mut map) = (vec![NONE; bits], vec![NONE; n]);
        let mut arena: Vec<u8> = Vec::with_capacity(self.arena.len() - self.garbage);
        let mut off = vec![0u32];
        let mut count: Vec<u32> = Vec::new();
        self.odd = false;
        for (id, new) in map.iter_mut().enumerate() {
            let files = self.files(id as u32).len() as u32;
            if files == 0 { continue; }
            let name = self.name(id as u32).as_bytes();
            let mut at = hash(name) & (bits - 1);
            while table[at] != NONE {
                let k = table[at] as usize;
                if &arena[off[k] as usize..off[k + 1] as usize] == name { break; }
                at = (at + 1) & (bits - 1);
            }
            if table[at] == NONE {
                table[at] = count.len() as u32;
                arena.extend_from_slice(name);
                off.push(arena.len() as u32);
                count.push(0);
            }
            *new = table[at];
            count[*new as usize] += files;
        }
        drop(table);
        for e in self.ents.iter_mut().filter(|e| e.name != NONE) { e.name = map[e.name as usize]; }
        arena.shrink_to_fit();
        off.shrink_to_fit();
        (self.arena, self.off, self.garbage) = (arena, off, 0);
        self.odd = (0..self.names()).any(|i| odd(self.name(i as u32)));
        self.list_files(count);
    }

    /// Makes the lists of files anew; `count` says how many each name has.
    fn list_files(&mut self, mut count: Vec<u32>) {
        let mut sum = 0;
        let mut start: Vec<u32> = Vec::with_capacity(count.len() + 1);
        for c in &mut count {
            start.push(sum);
            sum += std::mem::replace(c, sum);
        }
        start.push(sum);
        let mut post = vec![NONE; sum as usize];
        for (rec, e) in self.ents.iter().enumerate().filter(|(_, e)| e.name != NONE) {
            let at = &mut count[e.name as usize];
            post[*at as usize] = rec as u32;
            *at += 1;
        }
        (self.start, self.post, self.tail, self.sieve) = (start, post, Vec::new(), Sieve::new(&self.arena));
    }

    /// Folds in what the first scan found and drops the slack left by growth.
    pub(crate) fn shrink(&mut self) {
        self.rebuild();
        self.ents.shrink_to_fit();
    }
}

/// Makes room for `more` in steps of an eighth: a doubling Vec would double the index for one new file.
fn grow<T>(v: &mut Vec<T>, more: usize) {
    if v.capacity() - v.len() < more { v.reserve_exact(more + (v.len() / 8).max(1 << 12)); }
}

#[cfg(test)]
#[path = "index_tests.rs"]
mod tests;
