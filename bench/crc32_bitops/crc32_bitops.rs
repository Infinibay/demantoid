// Bitwise & Checksum Benchmark: Table-driven IEEE CRC32 + 64-bit bit-mixing (32 MiB)

fn main() {
    let buf_len: usize = 32 * 1024 * 1024;
    let mut buf = Vec::with_capacity(buf_len);
    for i in 0..buf_len {
        buf.push(((i.wrapping_mul(131).wrapping_add(17)) & 255) as u8);
    }

    let mut table = [0u32; 256];
    for i in 0..256usize {
        let mut c = i as u32;
        for _ in 0..8 {
            if (c & 1) != 0 {
                c = (c >> 1) ^ 0xEDB88320u32;
            } else {
                c >>= 1;
            }
        }
        table[i] = c;
    }

    let mut crc: u32 = 0xFFFFFFFFu32;
    for i in 0..buf_len {
        let idx = ((crc ^ (buf[i] as u32)) & 0xFF) as usize;
        crc = table[idx] ^ (crc >> 8);
    }
    crc ^= 0xFFFFFFFFu32;

    let mut mix: u64 = 0x9E3779B97F4A7C15u64;
    let mut pop_acc: u64 = 0;
    let mut i = 0usize;
    while i < buf_len {
        let w: u64 = (buf[i] as u64)
            | ((buf[i + 1] as u64) << 8)
            | ((buf[i + 2] as u64) << 16)
            | ((buf[i + 3] as u64) << 24)
            | ((buf[i + 4] as u64) << 32)
            | ((buf[i + 5] as u64) << 40)
            | ((buf[i + 6] as u64) << 48)
            | ((buf[i + 7] as u64) << 56);
        mix ^= w;
        mix = mix.rotate_left(13) ^ mix.rotate_right(7);
        mix = mix.wrapping_mul(0xBF58476D1CE4E5B9u64);
        pop_acc = pop_acc.wrapping_add(mix.count_ones() as u64);
        mix ^= mix >> 31;
        i += 8;
    }
    mix ^= pop_acc;

    println!("{} {}", crc, mix);
}
