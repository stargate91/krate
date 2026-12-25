use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use super::inspect::ape_footer_len;

struct Md5Hasher {
    state: [u32; 4],
    buf: [u8; 64],
    buf_len: usize,
    total_bytes: u64,
}

impl Md5Hasher {
    fn new() -> Self {
        Self {
            state: [0x67452301, 0xefcdab89, 0x98badcfe, 0x10325476],
            buf: [0u8; 64],
            buf_len: 0,
            total_bytes: 0,
        }
    }

    fn compress(state: &mut [u32; 4], block: &[u8; 64]) {
        const K: [u32; 64] = [
            0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee, 0xf57c0faf, 0x4787c62a, 0xa8304613, 0xfd469501,
            0x698098d8, 0x8b44f7af, 0xffff5bb1, 0x895cd7be, 0x6b901122, 0xfd987193, 0xa679438e, 0x49b40821,
            0xf61e2562, 0xc040b340, 0x265e5a51, 0xe9b6c7aa, 0xd62f105d, 0x02441453, 0xd8a1e681, 0xe7d3fbc8,
            0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed, 0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a,
            0xfffa3942, 0x8771f681, 0x6d9d6122, 0xfde5380c, 0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70,
            0x289b7ec6, 0xeaa127fa, 0xd4ef3085, 0x04881d05, 0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665,
            0xf4292244, 0x432aff97, 0xab9423a7, 0xfc93a039, 0x655b59c3, 0x8f0ccc92, 0xffeff47d, 0x85845dd1,
            0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1, 0xf7537e82, 0xbd3af235, 0x2ad7d2bb, 0xeb86d391,
        ];
        const S: [u32; 64] = [
            7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22,
            5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20,
            4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23,
            6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
        ];

        let mut m = [0u32; 16];
        for (i, word) in block.as_chunks::<4>().0.iter().enumerate() {
            m[i] = u32::from_le_bytes(*word);
        }
        let (mut a, mut b, mut c, mut d) = (state[0], state[1], state[2], state[3]);
        for i in 0..64 {
            let (f, g) = match i {
                0..=15 => ((b & c) | ((!b) & d), i),
                16..=31 => ((d & b) | ((!d) & c), (5 * i + 1) % 16),
                32..=47 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | (!d)), (7 * i) % 16),
            };
            let temp = d;
            d = c;
            c = b;
            let sum = a.wrapping_add(f).wrapping_add(K[i]).wrapping_add(m[g]);
            b = b.wrapping_add(sum.rotate_left(S[i]));
            a = temp;
        }
        state[0] = state[0].wrapping_add(a);
        state[1] = state[1].wrapping_add(b);
        state[2] = state[2].wrapping_add(c);
        state[3] = state[3].wrapping_add(d);
    }

    fn update(&mut self, mut data: &[u8]) {
        self.total_bytes += data.len() as u64;
        if self.buf_len > 0 {
            let take = (64 - self.buf_len).min(data.len());
            self.buf[self.buf_len..self.buf_len + take].copy_from_slice(&data[..take]);
            self.buf_len += take;
            data = &data[take..];
            if self.buf_len == 64 {
                let block = self.buf;
                Self::compress(&mut self.state, &block);
                self.buf_len = 0;
            }
        }
        let (chunks, rem) = data.as_chunks::<64>();
        for chunk in chunks {
            Self::compress(&mut self.state, chunk);
        }
        if !rem.is_empty() {
            self.buf[..rem.len()].copy_from_slice(rem);
            self.buf_len = rem.len();
        }
    }

    fn finish(mut self) -> String {
        let bit_len = self.total_bytes.wrapping_mul(8);
        self.buf[self.buf_len] = 0x80;
        self.buf_len += 1;
        if self.buf_len > 56 {
            self.buf[self.buf_len..64].fill(0);
            let block = self.buf;
            Self::compress(&mut self.state, &block);
            self.buf_len = 0;
        }
        self.buf[self.buf_len..56].fill(0);
        self.buf[56..64].copy_from_slice(&bit_len.to_le_bytes());
        let block = self.buf;
        Self::compress(&mut self.state, &block);

        let mut out = String::with_capacity(32);
        for w in self.state {
            for byte in w.to_le_bytes() {
                use std::fmt::Write;
                let _ = write!(out, "{byte:02x}");
            }
        }
        out
    }
}

fn hash_reader_range(f: &mut fs::File, start: u64, len: u64) -> Result<String, String> {
    f.seek(SeekFrom::Start(start))
        .map_err(|e| format!("Failed seeking for MD5 at offset {start}: {e}"))?;
    let mut hasher = Md5Hasher::new();
    let mut buf = [0u8; 65536];
    let mut remaining = len;
    while remaining > 0 {
        let to_read = (remaining as usize).min(buf.len());
        match f.read(&mut buf[..to_read]) {
            Ok(0) => {
                return Err(format!(
                    "Unexpected EOF while computing MD5 ({remaining} bytes remaining)"
                ));
            }
            Ok(n) => {
                hasher.update(&buf[..n]);
                remaining -= n as u64;
            }
            Err(e) => return Err(format!("Failed reading file for MD5: {e}")),
        }
    }
    Ok(hasher.finish())
}

fn find_riff_chunk_range(
    f: &mut fs::File,
    file_len: u64,
    target: &[u8; 4],
    is_aiff: bool,
) -> Result<Option<(u64, u64)>, String> {
    if file_len < 12 {
        return Ok(None);
    }
    let mut pos = 12u64;
    let mut hdr = [0u8; 8];
    while pos + 8 <= file_len {
        f.seek(SeekFrom::Start(pos))
            .map_err(|e| format!("Failed seeking RIFF/AIFF chunk at {pos}: {e}"))?;
        f.read_exact(&mut hdr)
            .map_err(|e| format!("Failed reading RIFF/AIFF chunk header at {pos}: {e}"))?;
        let id = &hdr[0..4];
        let size = if is_aiff {
            u32::from_be_bytes([hdr[4], hdr[5], hdr[6], hdr[7]]) as u64
        } else {
            u32::from_le_bytes([hdr[4], hdr[5], hdr[6], hdr[7]]) as u64
        };
        let data_start = pos + 8;
        let data_end = data_start.saturating_add(size).min(file_len);
        if id == target {
            if is_aiff && data_start + 8 <= data_end {
                return Ok(Some((data_start + 8, data_end - (data_start + 8))));
            }
            return Ok(Some((data_start, data_end - data_start)));
        }
        let padded = size + (size & 1);
        pos = data_start.saturating_add(padded);
    }
    Ok(None)
}

/// Computes MD5 hex digest of either the full file or its audio payload (excluding prepended/appended tags)
/// using streaming 64 KB reads without loading the whole file into memory.
pub fn compute_file_md5(path: &Path, audio_only: bool) -> Result<String, String> {
    let mut f = fs::File::open(path)
        .map_err(|e| format!("Failed to open file for MD5 ({}): {e}", path.display()))?;
    let meta = f
        .metadata()
        .map_err(|e| format!("Failed to stat file for MD5 ({}): {e}", path.display()))?;
    let file_len = meta.len();
    if !audio_only {
        return hash_reader_range(&mut f, 0, file_len);
    }

    let mut head = [0u8; 42];
    let mut head_read = 0usize;
    while head_read < head.len() {
        match f.read(&mut head[head_read..]) {
            Ok(0) => break,
            Ok(n) => head_read += n,
            Err(e) => {
                return Err(format!(
                    "Failed reading file header for MD5 ({}): {e}",
                    path.display()
                ));
            }
        }
    }
    let head_slice = &head[..head_read];

    if head_slice.starts_with(b"fLaC") && head_read >= 42 && (head_slice[4] & 0x7F) == 0 {
        let md5_slice = &head_slice[26..42];
        if md5_slice.iter().any(|&b| b != 0) {
            let mut hex = String::with_capacity(32);
            for b in md5_slice {
                use std::fmt::Write;
                let _ = write!(hex, "{b:02x}");
            }
            return Ok(hex);
        }
    }
    if head_read >= 12 && &head_slice[0..4] == b"RIFF" && &head_slice[8..12] == b"WAVE" {
        let (start, len) = find_riff_chunk_range(&mut f, file_len, b"data", false)?
            .ok_or_else(|| format!("WAVE file missing 'data' chunk ({})", path.display()))?;
        return hash_reader_range(&mut f, start, len);
    }
    if head_read >= 12
        && &head_slice[0..4] == b"FORM"
        && matches!(&head_slice[8..12], b"AIFF" | b"AIFC")
    {
        let (start, len) = find_riff_chunk_range(&mut f, file_len, b"SSND", true)?
            .ok_or_else(|| format!("AIFF file missing 'SSND' chunk ({})", path.display()))?;
        return hash_reader_range(&mut f, start, len);
    }

    let start = if head_read >= 10 && &head_slice[0..3] == b"ID3" {
        let size = ((head_slice[6] as usize & 0x7f) << 21)
            | ((head_slice[7] as usize & 0x7f) << 14)
            | ((head_slice[8] as usize & 0x7f) << 7)
            | (head_slice[9] as usize & 0x7f);
        let footer = if (head_slice[5] & 0x10) != 0 { 10 } else { 0 };
        ((10 + size + footer) as u64).min(file_len)
    } else {
        0
    };

    let mut end = file_len;
    if file_len >= start + 128 {
        let tail_len = (file_len - start).min(65536) as usize;
        f.seek(SeekFrom::End(-(tail_len as i64)))
            .map_err(|e| format!("Failed seeking file tail for MD5 ({}): {e}", path.display()))?;
        let mut tail = vec![0u8; tail_len];
        f.read_exact(&mut tail)
            .map_err(|e| format!("Failed reading file tail for MD5 ({}): {e}", path.display()))?;
        let mut rel_end = tail.len();
        if rel_end >= 128 && &tail[rel_end - 128..rel_end - 125] == b"TAG" {
            end -= 128;
            rel_end -= 128;
        }
        let ape_len = ape_footer_len(&tail, rel_end);
        if ape_len > 0 && end >= start + ape_len as u64 {
            end -= ape_len as u64;
        }
    }
    hash_reader_range(&mut f, start, end.saturating_sub(start))
}

