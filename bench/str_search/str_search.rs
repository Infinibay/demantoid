// Benchmark: Substring Search (Boyer-Moore-Horspool) + ASCII Lowercase & Word Count
// Generates a 10 MiB deterministic ASCII text buffer, lowercases it in place while
// counting words and computing a checksum, then runs BMH search for 4 patterns.

fn bmh_count(text: &[u8], pat: &[u8]) -> i64 {
    let n = text.len();
    let m = pat.len();
    if m == 0 || m > n {
        return 0;
    }
    let mut skip = [m; 256];
    for i in 0..(m - 1) {
        skip[pat[i] as usize] = m - 1 - i;
    }

    let mut count: i64 = 0;
    let mut i: usize = 0;
    let last = m - 1;
    while i <= n - m {
        let mut j = last as isize;
        while j >= 0 && text[i + j as usize] == pat[j as usize] {
            j -= 1;
        }
        if j < 0 {
            count += 1;
            i += 1;
        } else {
            i += skip[text[i + last] as usize];
        }
    }
    count
}

fn main() {
    let n: usize = 10 * 1024 * 1024;
    let mut buf = Vec::with_capacity(n);

    let vocab = b"TheQuickBrownFoxJumpsOverLazyDogDemantoidCompilerFastNativeLLVMNeedleHaystackBench";
    let offsets: [usize; 16] = [0, 3, 8, 13, 16, 21, 25, 29, 32, 41, 49, 53, 59, 63, 69, 77];
    let lengths: [usize; 16] = [3, 5, 5, 3, 5, 4, 4, 3, 9, 8, 4, 6, 4, 6, 8, 5];

    let mut state: u64 = 0x123456789ABCDEF0;
    let mut widx: i64 = 0;
    while buf.len() < n {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        let w = ((state >> 32) & 15) as usize;
        let off = offsets[w];
        let wlen = lengths[w];
        let mut k = 0;
        while k < wlen && buf.len() < n {
            buf.push(vocab[off + k]);
            k += 1;
        }
        if buf.len() < n {
            let sep = if (widx & 7) == 7 { b'\n' } else { b' ' };
            buf.push(sep);
        }
        widx += 1;
    }

    let mut word_count: i64 = 0;
    let mut in_word: i64 = 0;
    let mut checksum: u64 = 0;
    for i in 0..n {
        let mut b = buf[i];
        if b >= 65 && b <= 90 {
            b += 32;
            buf[i] = b;
        }
        if b > 32 {
            if in_word == 0 {
                word_count += 1;
                in_word = 1;
            }
        } else {
            in_word = 0;
        }
        checksum = checksum.wrapping_mul(31).wrapping_add(b as u64);
    }

    let mut matches: i64 = 0;
    for _ in 0..3 {
        matches += bmh_count(&buf, b"demantoid");
        matches += bmh_count(&buf, b"needle");
        matches += bmh_count(&buf, b"quick brown");
        matches += bmh_count(&buf, b"fox jumps");
    }

    println!("{} {} {}", matches, word_count, checksum);
}
