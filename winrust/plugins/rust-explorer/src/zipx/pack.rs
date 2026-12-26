//! One small file, read and compressed in memory by a worker thread.
use super::{*, deflate::Deflater, write::dos_time_of};
use crate::exact as fs;
use std::{io, path::Path};

/// A file compressed in memory by a worker thread, ready to be written.
pub struct Prepared {
    pub(super) name: String,
    pub(super) time: (u16, u16),
    pub(super) method: u16,
    pub(super) crc: u32,
    pub(super) usize: u64,
    pub(super) data: Vec<u8>,
}

impl Prepared {
    pub fn uncompressed_size(&self) -> u64 {
        self.usize
    }
}

/// One worker thread's tables and read buffer, kept from file to file.
pub struct Packer { deflater: Deflater, raw: Vec<u8> }

impl Packer {
    pub fn new() -> Self { Packer { deflater: Deflater::new(), raw: Vec::new() } }

    /// Reads and compresses one file, opened once. None: it is bigger than `max` by now and must not all sit in memory.
    pub fn prepare(&mut self, name: String, path: &Path, max: u64) -> io::Result<Option<Prepared>> {
        use std::{io::Read, os::windows::fs::OpenOptionsExt};
        const SEQUENTIAL: u32 = 0x0800_0000; // FILE_FLAG_SEQUENTIAL_SCAN
        let f = fs::OpenOptions::new().read(true).custom_flags(SEQUENTIAL).open(fs::exact(path))?;
        let md = f.metadata()?;
        if md.len() > max { return Ok(None); }
        let raw = &mut self.raw;
        raw.clear();
        raw.reserve(md.len() as usize + 1); // one more: the read that finds the end needs no second buffer
        // a file that grows while it is read stays bounded, too
        if f.take(max + 1).read_to_end(raw)? as u64 > max { return Ok(None); }
        let (time, crc, usize) = (dos_time_of(md.modified().ok()), crc32(0, raw), raw.len() as u64);
        let data = self.deflater.whole(raw);
        Ok(Some(if raw.is_empty() || data.len() >= raw.len() {
            Prepared { name, time, method: 0, crc, usize, data: raw.clone() }
        } else {
            Prepared { name, time, method: 8, crc, usize, data }
        }))
    }
}
