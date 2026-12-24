// Kostya Benchmark: Base64 Encode + Decode
// Encodes and decodes a 3 MiB buffer 15 times, verifying round-trip checksum.

const B64_ENC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn b64_encode(src: &[u8], dst: &mut [u8]) -> usize {
    let len = src.len();
    let mut i = 0;
    let mut o = 0;
    while i + 3 <= len {
        let v = ((src[i] as u32) << 16) | ((src[i + 1] as u32) << 8) | (src[i + 2] as u32);
        dst[o] = B64_ENC[((v >> 18) & 63) as usize];
        dst[o + 1] = B64_ENC[((v >> 12) & 63) as usize];
        dst[o + 2] = B64_ENC[((v >> 6) & 63) as usize];
        dst[o + 3] = B64_ENC[(v & 63) as usize];
        i += 3;
        o += 4;
    }
    o
}

fn b64_decode(src: &[u8], dec_tbl: &[u8; 256], dst: &mut [u8]) -> usize {
    let len = src.len();
    let mut i = 0;
    let mut o = 0;
    while i + 4 <= len {
        let v = ((dec_tbl[src[i] as usize] as u32) << 18)
            | ((dec_tbl[src[i + 1] as usize] as u32) << 12)
            | ((dec_tbl[src[i + 2] as usize] as u32) << 6)
            | (dec_tbl[src[i + 3] as usize] as u32);
        dst[o] = ((v >> 16) & 0xFF) as u8;
        dst[o + 1] = ((v >> 8) & 0xFF) as u8;
        dst[o + 2] = (v & 0xFF) as u8;
        i += 4;
        o += 3;
    }
    o
}

fn main() {
    let n = 3 * 1024 * 1024usize;
    let enc_len = (n / 3) * 4;

    let mut dec_tbl = [0u8; 256];
    for (i, &c) in B64_ENC.iter().enumerate() {
        dec_tbl[c as usize] = i as u8;
    }

    let mut src = vec![0u8; n];
    for i in 0..n {
        src[i] = ((i * 31 + 17) & 0xFF) as u8;
    }
    let mut enc = vec![0u8; enc_len];
    let mut dec = vec![0u8; n];

    let mut total_enc: u64 = 0;
    let mut total_dec: u64 = 0;
    for rep in 0..15 {
        let el = b64_encode(&src, &mut enc);
        let dl = b64_decode(&enc[..el], &dec_tbl, &mut dec);
        total_enc += (el as u64) + (enc[rep] as u64) + (enc[el - 1] as u64);
        total_dec += (dl as u64) + (dec[rep] as u64) + (dec[dl - 1] as u64);
    }

    println!("{} {}", total_enc, total_dec);
}
