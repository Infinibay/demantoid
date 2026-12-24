// Classic Algorithm Benchmark: In-Place Quicksort (2,000,000 Int64s)
// Hoare partition with tail-recursion elimination.

fn quicksort(a: &mut [i64], mut lo: isize, mut hi: isize) {
    while lo < hi {
        let mid = lo + ((hi - lo) >> 1);
        let pivot = a[mid as usize];
        let mut i = lo;
        let mut j = hi;
        while i <= j {
            while a[i as usize] < pivot {
                i += 1;
            }
            while a[j as usize] > pivot {
                j -= 1;
            }
            if i <= j {
                a.swap(i as usize, j as usize);
                i += 1;
                j -= 1;
            }
        }
        if j - lo < hi - i {
            if lo < j {
                quicksort(a, lo, j);
            }
            lo = i;
        } else {
            if i < hi {
                quicksort(a, i, hi);
            }
            hi = j;
        }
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

    quicksort(&mut arr, 0, (n - 1) as isize);

    let mut ok = 1;
    for i in 1..n {
        if arr[i - 1] > arr[i] {
            ok = 0;
            break;
        }
    }

    println!("{} {} {} {}", ok, arr[0], arr[n / 2], arr[n - 1]);
}
