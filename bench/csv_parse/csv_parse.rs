// Benchmark: In-Memory CSV Parsing (500,000 synthetic rows)
// Generates 500,000 rows of "id,price_cents,qty,cat_code,flag\n" in memory,
// then parses the byte buffer without regex into integer totals and checksums.

#[inline(always)]
fn push_u64_ascii(buf: &mut Vec<u8>, mut v: u64) {
    if v == 0 {
        buf.push(b'0');
        return;
    }
    let mut tmp = [0u8; 24];
    let mut n = 0usize;
    while v > 0 {
        tmp[n] = b'0' + (v % 10) as u8;
        n += 1;
        v /= 10;
    }
    while n > 0 {
        n -= 1;
        buf.push(tmp[n]);
    }
}

fn main() {
    let num_rows: usize = 500_000;
    let mut buf = Vec::with_capacity(num_rows * 32);

    let mut state: u64 = 0x9E3779B97F4A7C15;
    for i in 0..num_rows {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let id = (i + 1) as u64;
        let price = ((state >> 16) % 100_000) + 1;
        let qty = ((state >> 33) % 50) + 1;
        let cat = (state >> 40) % 20;
        let flag = (state >> 48) & 1;

        push_u64_ascii(&mut buf, id);
        buf.push(b',');
        push_u64_ascii(&mut buf, price);
        buf.push(b',');
        push_u64_ascii(&mut buf, qty);
        buf.push(b',');
        push_u64_ascii(&mut buf, cat);
        buf.push(b',');
        push_u64_ascii(&mut buf, flag);
        buf.push(b'\n');
    }

    let len = buf.len();
    let mut total_rows: i64 = 0;
    let mut revenue: i64 = 0;
    let mut checksum: u64 = 0;
    let mut cat_totals = [0i64; 20];

    for _ in 0..3 {
        let mut p: usize = 0;
        while p < len {
            let mut id: i64 = 0;
            while p < len && buf[p] != b',' {
                id = id * 10 + (buf[p] - 48) as i64;
                p += 1;
            }
            p += 1;

            let mut price: i64 = 0;
            while p < len && buf[p] != b',' {
                price = price * 10 + (buf[p] - 48) as i64;
                p += 1;
            }
            p += 1;

            let mut qty: i64 = 0;
            while p < len && buf[p] != b',' {
                qty = qty * 10 + (buf[p] - 48) as i64;
                p += 1;
            }
            p += 1;

            let mut cat: i64 = 0;
            while p < len && buf[p] != b',' {
                cat = cat * 10 + (buf[p] - 48) as i64;
                p += 1;
            }
            p += 1;

            let mut flag: i64 = 0;
            while p < len && buf[p] != b'\n' {
                flag = flag * 10 + (buf[p] - 48) as i64;
                p += 1;
            }
            p += 1;

            total_rows += 1;
            if flag == 1 {
                revenue += price * qty;
            }
            cat_totals[cat as usize] += qty;
            checksum = checksum
                .wrapping_mul(131)
                .wrapping_add((id + price * 3 + qty * 7 + cat * 11 + flag) as u64);
        }
    }

    let mut cat_weighted: i64 = 0;
    for c in 0..20 {
        cat_weighted += cat_totals[c] * (c as i64 + 1);
    }

    println!("{} {} {} {}", total_rows, revenue, cat_weighted, checksum);
}
