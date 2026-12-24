// Compression Benchmark: Fast LZ77/LZ4-style hash-table compressor + decompressor
// 8 MiB structured repetitive byte buffer, repeated 4 times with round-trip verification.

fn lz_compress(src: &[u8], dst: &mut [u8], ht: &mut [i32]) -> usize {
    for h in ht.iter_mut() {
        *h = -1;
    }

    let src_len = src.len();
    let mut anchor: usize = 0;
    let mut pos: usize = 0;
    let limit = src_len - 12;
    let mut out_pos: usize = 0;

    while pos < limit {
        let v: u32 = (src[pos] as u32)
            | ((src[pos + 1] as u32) << 8)
            | ((src[pos + 2] as u32) << 16)
            | ((src[pos + 3] as u32) << 24);
        let h = ((v.wrapping_mul(2654435761u32) >> 20) & 4095) as usize;
        let cand_i32 = ht[h];
        ht[h] = pos as i32;

        if cand_i32 >= 0 {
            let cand = cand_i32 as usize;
            let dist = pos - cand;
            if dist <= 65535
                && dist > 0
                && src[cand] == src[pos]
                && src[cand + 1] == src[pos + 1]
                && src[cand + 2] == src[pos + 2]
                && src[cand + 3] == src[pos + 3]
            {
                let mut mlen: usize = 4;
                while pos + mlen < limit && src[cand + mlen] == src[pos + mlen] {
                    mlen += 1;
                }

                let lit_len = pos - anchor;
                let m_code = mlen - 4;
                let tok_lit = if lit_len < 15 { lit_len } else { 15 } as u8;
                let tok_mat = if m_code < 15 { m_code } else { 15 } as u8;
                dst[out_pos] = (tok_lit << 4) | tok_mat;
                out_pos += 1;

                if lit_len >= 15 {
                    let mut rem = lit_len - 15;
                    while rem >= 255 {
                        dst[out_pos] = 255;
                        out_pos += 1;
                        rem -= 255;
                    }
                    dst[out_pos] = rem as u8;
                    out_pos += 1;
                }

                for k in 0..lit_len {
                    dst[out_pos] = src[anchor + k];
                    out_pos += 1;
                }

                dst[out_pos] = (dist & 255) as u8;
                dst[out_pos + 1] = ((dist >> 8) & 255) as u8;
                out_pos += 2;

                if m_code >= 15 {
                    let mut rem = m_code - 15;
                    while rem >= 255 {
                        dst[out_pos] = 255;
                        out_pos += 1;
                        rem -= 255;
                    }
                    dst[out_pos] = rem as u8;
                    out_pos += 1;
                }

                pos += mlen;
                anchor = pos;
                continue;
            }
        }
        pos += 1;
    }

    let lit_len = src_len - anchor;
    let tok_lit = if lit_len < 15 { lit_len } else { 15 } as u8;
    dst[out_pos] = tok_lit << 4;
    out_pos += 1;
    if lit_len >= 15 {
        let mut rem = lit_len - 15;
        while rem >= 255 {
            dst[out_pos] = 255;
            out_pos += 1;
            rem -= 255;
        }
        dst[out_pos] = rem as u8;
        out_pos += 1;
    }
    for k in 0..lit_len {
        dst[out_pos] = src[anchor + k];
        out_pos += 1;
    }

    out_pos
}

fn lz_decompress(comp: &[u8], comp_len: usize, dst: &mut [u8]) -> usize {
    let mut ip: usize = 0;
    let mut op: usize = 0;

    while ip < comp_len {
        let tok = comp[ip] as usize;
        ip += 1;

        let mut lit_len = tok >> 4;
        if lit_len == 15 {
            loop {
                let b = comp[ip] as usize;
                ip += 1;
                lit_len += b;
                if b != 255 {
                    break;
                }
            }
        }
        for _ in 0..lit_len {
            dst[op] = comp[ip];
            op += 1;
            ip += 1;
        }
        if ip >= comp_len {
            break;
        }

        let offset = (comp[ip] as usize) | ((comp[ip + 1] as usize) << 8);
        ip += 2;

        let m_code = tok & 15;
        let mut mlen = m_code + 4;
        if m_code == 15 {
            loop {
                let b = comp[ip] as usize;
                ip += 1;
                mlen += b;
                if b != 255 {
                    break;
                }
            }
        }

        let mut mpos = op - offset;
        for _ in 0..mlen {
            dst[op] = dst[mpos];
            op += 1;
            mpos += 1;
        }
    }

    op
}

fn main() {
    let buf_len: usize = 8 * 1024 * 1024;
    let comp_cap = buf_len + buf_len / 16 + 64;

    let mut src = vec![0u8; buf_len];
    let mut comp = vec![0u8; comp_cap];
    let mut decomp = vec![0u8; buf_len];
    let mut ht = vec![-1i32; 4096];

    let mut state: u32 = 0x12345678u32;
    for i in 0..buf_len {
        if (i & 63) < 40 {
            src[i] = (((i & 31) + ((i >> 10) & 15) * 3) & 255) as u8;
        } else {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            src[i] = (state & 255) as u8;
        }
    }

    let mut last_comp_len: usize = 0;
    let mut mismatches: i64 = 0;
    for _ in 0..4 {
        last_comp_len = lz_compress(&src, &mut comp, &mut ht);
        let dec_len = lz_decompress(&comp, last_comp_len, &mut decomp);
        if dec_len != buf_len {
            mismatches += 1;
        }
        for i in 0..buf_len {
            if decomp[i] != src[i] {
                mismatches += 1;
            }
        }
    }

    let mut checksum: u64 = 14695981039346656037u64;
    for i in 0..last_comp_len {
        checksum ^= comp[i] as u64;
        checksum = checksum.wrapping_mul(1099511628211u64);
    }

    println!("{} {} {}", last_comp_len, mismatches, checksum);
}
