// Classic Algorithm Benchmark: Iterative Bottom-Up Mergesort (2,000,000 Int64s)
// Ping-pong merge passes between primary array and auxiliary buffer.

fn merge_pass(src: &[i64], dst: &mut [i64], n: usize, width: usize) {
    let mut left: usize = 0;
    while left < n {
        let mid = (left + width).min(n);
        let right = (left + width * 2).min(n);

        let mut i = left;
        let mut j = mid;
        let mut k = left;
        while i < mid && j < right {
            if src[i] <= src[j] {
                dst[k] = src[i];
                i += 1;
            } else {
                dst[k] = src[j];
                j += 1;
            }
            k += 1;
        }
        while i < mid {
            dst[k] = src[i];
            i += 1;
            k += 1;
        }
        while j < right {
            dst[k] = src[j];
            j += 1;
            k += 1;
        }
        left += width * 2;
    }
}

fn main() {
    let n: usize = 2_000_000;
    let mut arr = Vec::with_capacity(n);
    let mut state: u64 = 0x123456789ABCDEF0;
    for _ in 0..n {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        arr.push((state >> 1) as i64);
    }
    let mut aux = vec![0i64; n];

    let mut from_arr = true;
    let mut width: usize = 1;
    while width < n {
        if from_arr {
            merge_pass(&arr, &mut aux, n, width);
        } else {
            merge_pass(&aux, &mut arr, n, width);
        }
        from_arr = !from_arr;
        width *= 2;
    }
    if !from_arr {
        arr.copy_from_slice(&aux);
    }

    let mut ok = 1;
    for i in 1..n {
        if arr[i - 1] > arr[i] {
            ok = 0;
            break;
        }
    }

    println!("{} {} {} {}", ok, arr[0], arr[n / 2], arr[n - 1]);
}
