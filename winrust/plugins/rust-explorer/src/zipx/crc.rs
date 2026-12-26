//! CRC-32 as ZIP has it.
// ---------- CRC-32 ----------

const fn crc_tables() -> [[u32; 256]; 8] {
    let mut t = [[0u32; 256]; 8];
    let mut i = 0;
    while i < 256 {
        let mut c = i as u32;
        let mut k = 0;
        while k < 8 {
            c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            k += 1;
        }
        t[0][i] = c;
        i += 1;
    }
    let mut i = 0;
    while i < 256 {
        let mut s = 1;
        while s < 8 {
            t[s][i] = (t[s - 1][i] >> 8) ^ t[0][(t[s - 1][i] & 0xFF) as usize];
            s += 1;
        }
        i += 1;
    }
    t
}
static CRC: [[u32; 256]; 8] = crc_tables();

/// CRC-32 of `data` continuing `crc` (start with 0).
pub fn crc32(crc: u32, data: &[u8]) -> u32 {
    #[cfg(target_arch = "x86_64")]
    if data.len() >= 64 && std::arch::is_x86_feature_detected!("pclmulqdq") && std::arch::is_x86_feature_detected!("sse4.1") {
        let whole = data.len() & !15;
        // SAFETY: the processor has both, and `folded` gets at least 64 bytes, a multiple of 16.
        return by_table(unsafe { folded(!crc, &data[..whole]) }, &data[whole..]);
    }
    by_table(!crc, data)
}

/// Carry-less multiplication folds 64 bytes at a time: "Fast CRC Computation for Generic Polynomials Using PCLMULQDQ" (Intel).
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "pclmulqdq,sse4.1")]
unsafe fn folded(crc: u32, data: &[u8]) -> u32 {
    use std::arch::x86_64::*;
    let (blocks, _) = data.as_chunks::<16>();
    // SAFETY: an unaligned read of the 16 bytes of `b`.
    let load = |b: &[u8; 16]| unsafe { _mm_loadu_si128(b.as_ptr().cast()) };
    let fold = |x: __m128i, k: __m128i, next: __m128i| _mm_xor_si128(_mm_xor_si128(_mm_clmulepi64_si128::<0x00>(x, k), _mm_clmulepi64_si128::<0x11>(x, k)), next);
    let mut x = [load(&blocks[0]), load(&blocks[1]), load(&blocks[2]), load(&blocks[3])];
    x[0] = _mm_xor_si128(x[0], _mm_cvtsi32_si128(crc as i32));
    let k = _mm_set_epi64x(0x01_c6e4_1596, 0x01_5444_2bd4);
    let (fours, rest) = blocks[4..].as_chunks::<4>();
    for f in fours {
        for i in 0..4 { x[i] = fold(x[i], k, load(&f[i])); }
    }
    let k = _mm_set_epi64x(0x00_ccaa_009e, 0x01_7519_97d0);
    let mut y = x[0];
    for next in &x[1..] { y = fold(y, k, *next); }
    for b in rest { y = fold(y, k, load(b)); }
    // 128 bits to 64, then Barrett reduction to 32
    let low = _mm_setr_epi32(!0, 0, !0, 0);
    y = _mm_xor_si128(_mm_srli_si128::<8>(y), _mm_clmulepi64_si128::<0x10>(y, k));
    y = _mm_xor_si128(_mm_srli_si128::<4>(y), _mm_clmulepi64_si128::<0x00>(_mm_and_si128(y, low), _mm_set_epi64x(0, 0x01_63cd_6124)));
    let p = _mm_set_epi64x(0x01_f701_1641, 0x01_db71_0641);
    let t = _mm_and_si128(_mm_clmulepi64_si128::<0x10>(_mm_and_si128(y, low), p), low);
    _mm_extract_epi32::<1>(_mm_xor_si128(y, _mm_clmulepi64_si128::<0x00>(t, p))) as u32
}

fn by_table(mut c: u32, data: &[u8]) -> u32 {
    let mut ch = data.chunks_exact(8);
    for b in &mut ch {
        let lo = u32::from_le_bytes([b[0], b[1], b[2], b[3]]) ^ c;
        let hi = u32::from_le_bytes([b[4], b[5], b[6], b[7]]);
        c = CRC[7][(lo & 0xFF) as usize]
            ^ CRC[6][((lo >> 8) & 0xFF) as usize]
            ^ CRC[5][((lo >> 16) & 0xFF) as usize]
            ^ CRC[4][(lo >> 24) as usize]
            ^ CRC[3][(hi & 0xFF) as usize]
            ^ CRC[2][((hi >> 8) & 0xFF) as usize]
            ^ CRC[1][((hi >> 16) & 0xFF) as usize]
            ^ CRC[0][(hi >> 24) as usize];
    }
    for &b in ch.remainder() {
        c = CRC[0][((c ^ b as u32) & 0xFF) as usize] ^ (c >> 8);
    }
    !c
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_ways_agree_at_every_length() {
        let data: Vec<u8> = (0..3000u32).map(|i| (i.wrapping_mul(2654435761) >> 21) as u8).collect();
        for len in (0..400).chain([1000, 2047, 2048, 2999]) {
            for (from, crc) in [(0, 0), (1, 0xDEAD_BEEF)] {
                let d = &data[from..(from + len).min(data.len())];
                assert_eq!(crc32(crc, d), by_table(!crc, d), "{len}");
            }
        }
    }
}
