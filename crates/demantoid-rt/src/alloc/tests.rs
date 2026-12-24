//! Comprehensive unit & stress tests for the Demantoid Memory Engine (DME).

use core::ptr;
use std::sync::mpsc;
use std::thread;

use super::os_vm::{os_page_size, os_vm_caps, CAP_MADV_DONTNEED, CAP_MREMAP};
use super::{
    dme_alloc, dme_alloc_zeroed, dme_free, dme_purge_thread, dme_realloc, dme_stats,
    dme_usable_size, size_to_class, AllocHint, MAX_LARGE_SIZE, MAX_SMALL_SIZE, NUM_SIZE_CLASSES,
    SIZE_CLASSES,
};
use crate::mem::{dm_pool_contains, dm_pool_free, dm_pool_get_ptr, dm_pool_insert, dm_pool_len, dm_pool_new, dm_pool_remove};

#[test]
fn test_size_classes_exact_and_bounded_waste() {
    for sz in 0..=MAX_SMALL_SIZE {
        let c = size_to_class(sz);
        assert!(c < NUM_SIZE_CLASSES, "out of range class for sz={sz}");
        let cls = SIZE_CLASSES[c];
        assert!(cls >= sz.max(1), "class {cls} < sz {sz}");
        if c > 0 {
            assert!(
                SIZE_CLASSES[c - 1] < sz,
                "non-minimal class {cls} (prev={}) for sz={sz}",
                SIZE_CLASSES[c - 1]
            );
        }
        if sz >= 64 {
            // Internal fragmentation bounded to <= 25% worst case (<= 12.5% average).
            assert!(cls * 4 <= sz * 5, "excessive waste: sz={sz}, cls={cls}");
        }
    }
}

#[test]
fn test_os_vm_caps_and_page_size() {
    let ps = os_page_size();
    assert!(ps >= 4096 && ps.is_power_of_two(), "invalid page size {ps}");
    let caps = os_vm_caps();
    #[cfg(target_os = "linux")]
    {
        assert_ne!(caps & CAP_MREMAP, 0);
        assert_ne!(caps & CAP_MADV_DONTNEED, 0);
    }
    let _ = (caps, CAP_MREMAP, CAP_MADV_DONTNEED);
}

#[test]
fn test_small_large_huge_alloc_realloc_and_alignment() {
    unsafe {
        let test_sizes = [
            1usize,
            7,
            16,
            24,
            33,
            128,
            513,
            4096,
            16384,
            MAX_SMALL_SIZE,
            MAX_SMALL_SIZE + 1,
            128 * 1024,
            512 * 1024,
            MAX_LARGE_SIZE,
            MAX_LARGE_SIZE + 4096,
            3 * 1024 * 1024,
        ];

        for &sz in &test_sizes {
            let p = dme_alloc_zeroed(sz, AllocHint::General);
            assert!(!p.is_null(), "alloc failed for sz={sz}");
            assert_eq!((p as usize) % 16, 0, "not 16B aligned for sz={sz}");
            assert!(dme_usable_size(p) >= sz);
            // Verify zero-initialized
            assert_eq!(*p, 0);
            assert_eq!(*p.add(sz - 1), 0);

            // Fill with deterministic pattern
            let tag = (sz & 0xFF) as u8 ^ 0xA5;
            ptr::write_bytes(p, tag, sz.min(4096));
            *p.add(sz - 1) = tag;

            // Grow via dme_realloc (including Linux mremap fast-path for Huge!)
            let grown_sz = sz.saturating_add(sz / 2).max(sz + 64);
            let p2 = dme_realloc(p, grown_sz, AllocHint::Growable);
            assert!(!p2.is_null());
            assert_eq!((p2 as usize) % 16, 0);
            assert!(dme_usable_size(p2) >= grown_sz);
            assert_eq!(*p2, tag);
            assert_eq!(*p2.add(sz - 1), tag);

            dme_free(p2);
        }
    }
}

#[test]
fn test_burst_scratch_and_rss_purge() {
    unsafe {
        let mut ptrs = Vec::with_capacity(4096);
        for i in 0..4096usize {
            let sz = 64 + (i % 512);
            let hint = if i % 2 == 0 {
                AllocHint::Scratch
            } else {
                AllocHint::Immutable
            };
            let p = dme_alloc(sz, hint);
            assert!(!p.is_null());
            *p = (i & 0xFF) as u8;
            ptrs.push((p, (i & 0xFF) as u8));
        }
        for (p, expected) in ptrs {
            assert_eq!(*p, expected);
            dme_free(p);
        }
        dme_purge_thread();
        let st = dme_stats();
        assert!(st.segments_allocated >= 1);
    }
}

#[test]
fn test_multithreaded_producer_consumer_cross_frees() {
    let before = dme_stats();
    let (tx, rx) = mpsc::channel::<(usize, usize, u8)>();

    let producers: Vec<_> = (0..4)
        .map(|tid| {
            let tx = tx.clone();
            thread::spawn(move || unsafe {
                for i in 0..600usize {
                    let sz = match i % 5 {
                        0 => 24,
                        1 => 192,
                        2 => 4096,
                        3 => 96 * 1024, // Large (multi-slice)
                        _ => 2 * 1024 * 1024 + 8192, // Huge
                    };
                    let tag = ((tid * 37 + i) & 0xFF) as u8;
                    let p = dme_alloc(sz, AllocHint::General);
                    assert!(!p.is_null());
                    *p = tag;
                    *p.add(sz - 1) = tag ^ 0x5A;
                    tx.send((p as usize, sz, tag)).unwrap();
                }
            })
        })
        .collect();
    drop(tx);

    let consumer = thread::spawn(move || unsafe {
        let mut count = 0usize;
        for (addr, sz, tag) in rx {
            let p = addr as *mut u8;
            assert_eq!(*p, tag);
            assert_eq!(*p.add(sz - 1), tag ^ 0x5A);
            dme_free(p);
            count += 1;
        }
        dme_purge_thread();
        count
    });

    for p in producers {
        p.join().unwrap();
    }
    let total = consumer.join().unwrap();
    assert_eq!(total, 2400);
    let after = dme_stats();
    assert!(
        after.remote_frees > before.remote_frees,
        "expected lock-free remote frees to be recorded"
    );
}

#[test]
fn test_abandoned_segment_safe_free_after_owner_thread_exits() {
    let (tx, rx) = mpsc::channel::<Vec<(usize, usize, u8)>>();
    let worker = thread::spawn(move || unsafe {
        let mut batch = Vec::with_capacity(200);
        for i in 0..200usize {
            let sz = if i % 10 == 0 { 96 * 1024 } else { 128 };
            let tag = (i & 0xFF) as u8;
            let p = dme_alloc(sz, AllocHint::General);
            assert!(!p.is_null());
            *p = tag;
            *p.add(sz - 1) = tag ^ 0xFF;
            batch.push((p as usize, sz, tag));
        }
        tx.send(batch).unwrap();
        // Worker thread exits here, abandoning its segment while `batch` is still live!
    });
    worker.join().unwrap();

    let batch = rx.recv().unwrap();
    unsafe {
        for (addr, sz, tag) in batch {
            let p = addr as *mut u8;
            assert_eq!(*p, tag);
            assert_eq!(*p.add(sz - 1), tag ^ 0xFF);
            dme_free(p);
        }
    }
}

#[test]
fn test_dm_pool_o1_freelist_reuse_and_generation_safety() {
    unsafe {
        let mut pool = dm_pool_new(core::mem::size_of::<u64>());
        let mut handles = Vec::with_capacity(2000);
        for i in 0..2000u64 {
            let h = dm_pool_insert(&mut pool, &i as *const u64 as *const core::ffi::c_void);
            handles.push((h, i));
        }
        assert_eq!(dm_pool_len(&pool), 2000);

        // Remove all even-indexed entries
        let mut removed = Vec::new();
        for (idx, &(h, _)) in handles.iter().enumerate() {
            if idx % 2 == 0 {
                assert!(dm_pool_remove(&mut pool, h));
                assert!(!dm_pool_contains(&pool, h));
                removed.push(h);
            }
        }
        assert_eq!(dm_pool_len(&pool), 1000);

        // Re-insert 1000 elements: must reuse freed slots without growing cap
        let cap_before = pool.cap;
        let mut reused = Vec::with_capacity(1000);
        for i in 10_000..11_000u64 {
            let h = dm_pool_insert(&mut pool, &i as *const u64 as *const core::ffi::c_void);
            assert!(h.gen >= 2, "reused slot must bump generation");
            reused.push((h, i));
        }
        assert_eq!(pool.cap, cap_before, "O(1) freelist must reuse freed slots");
        assert_eq!(dm_pool_len(&pool), 2000);

        // Old handles must still be stale even though their slot indices were reused
        for old_h in removed {
            assert!(!dm_pool_contains(&pool, old_h));
        }
        // New handles must read back exact values
        for (h, val) in reused {
            let p = dm_pool_get_ptr(&pool, h) as *const u64;
            assert_eq!(*p, val);
        }
        dm_pool_free(&mut pool);
    }
}

#[test]
fn test_large_inplace_slice_grow_and_profiles() {
    use super::{dm_rt_alloc_get_profile, dm_rt_alloc_set_profile, DmeProfile};
    unsafe {
        // Test zero-copy in-place slice expansion for a Large allocation (64 KiB -> 192 KiB -> 320 KiB)
        let before = dme_stats();
        let p = dme_alloc(64 * 1024, AllocHint::Growable);
        assert!(!p.is_null());
        *p = 0x42;
        *p.add(64 * 1024 - 1) = 0x99;

        let p2 = dme_realloc(p, 192 * 1024, AllocHint::Growable);
        assert_eq!(p2, p, "expected zero-copy in-place slice expansion");
        assert_eq!(*p2, 0x42);
        assert_eq!(*p2.add(64 * 1024 - 1), 0x99);
        assert!(dme_usable_size(p2) >= 192 * 1024);

        let p3 = dme_realloc(p2, 320 * 1024, AllocHint::Growable);
        assert_eq!(p3, p, "expected second zero-copy in-place slice expansion");
        assert_eq!(*p3, 0x42);
        assert_eq!(*p3.add(64 * 1024 - 1), 0x99);
        dme_free(p3);

        let after = dme_stats();
        assert!(
            after.inplace_slice_grows >= before.inplace_slice_grows + 2,
            "expected inplace_slice_grows counter to advance"
        );

        // Test profile switching round-trip (restore Balanced afterwards)
        let orig = dm_rt_alloc_get_profile();
        dm_rt_alloc_set_profile(DmeProfile::LowFootprint as u8);
        assert_eq!(dm_rt_alloc_get_profile(), DmeProfile::LowFootprint as u8);
        let tmp = dme_alloc(4096, AllocHint::Scratch);
        assert!(!tmp.is_null());
        dme_free(tmp);

        dm_rt_alloc_set_profile(DmeProfile::Realtime as u8);
        assert_eq!(dm_rt_alloc_get_profile(), DmeProfile::Realtime as u8);
        dm_rt_alloc_set_profile(orig);
    }
}

#[test]
#[ignore]
fn bench_dme_vs_libc_malloc() {
    use core::ffi::c_void;
    use core::hint::black_box;
    use std::time::Instant;

    extern "C" {
        fn malloc(size: usize) -> *mut c_void;
        fn realloc(ptr: *mut c_void, size: usize) -> *mut c_void;
        fn free(ptr: *mut c_void);
    }

    // Warm up DME thread heap once.
    unsafe {
        let w = dme_alloc(64, AllocHint::General);
        dme_free(w);
    }

    // 1. Small 64B hot alloc/free loop (2M iterations)
    const SMALL_ITERS: usize = 2_000_000;
    let t0 = Instant::now();
    unsafe {
        for _ in 0..SMALL_ITERS {
            let p = dme_alloc(black_box(64), AllocHint::General);
            *p = 1;
            black_box(p);
            dme_free(p);
        }
    }
    let dme_small = t0.elapsed();

    let t1 = Instant::now();
    unsafe {
        for _ in 0..SMALL_ITERS {
            let p = malloc(black_box(64)) as *mut u8;
            *p = 1;
            black_box(p);
            free(p as *mut c_void);
        }
    }
    let libc_small = t1.elapsed();

    // 2. Bursty batch alloc + free (4096 mixed objects x 200 bursts)
    const BURST_N: usize = 4096;
    const BURSTS: usize = 200;
    let mut buf = Vec::with_capacity(BURST_N);
    let t2 = Instant::now();
    unsafe {
        for _ in 0..BURSTS {
            for i in 0..BURST_N {
                let sz = 24 + ((i * 73) & 1023);
                let p = dme_alloc(sz, AllocHint::Scratch);
                *p = i as u8;
                buf.push(p);
            }
            for p in buf.drain(..) {
                dme_free(p);
            }
        }
    }
    let dme_burst = t2.elapsed();

    let t3 = Instant::now();
    unsafe {
        for _ in 0..BURSTS {
            for i in 0..BURST_N {
                let sz = 24 + ((i * 73) & 1023);
                let p = malloc(sz) as *mut u8;
                *p = i as u8;
                buf.push(p);
            }
            for p in buf.drain(..) {
                free(p as *mut c_void);
            }
        }
    }
    let libc_burst = t3.elapsed();

    // 3. Large buffer growth: 64 KiB -> 1.5 MiB in 64 KiB steps (200 cycles)
    const GROW_CYCLES: usize = 200;
    let t4 = Instant::now();
    unsafe {
        for _ in 0..GROW_CYCLES {
            let mut p = dme_alloc(64 * 1024, AllocHint::Growable);
            *p = 7;
            for step in 2..=24 {
                p = dme_realloc(p, step * 64 * 1024, AllocHint::Growable);
                *p.add((step - 1) * 64 * 1024) = step as u8;
            }
            black_box(p);
            dme_free(p);
        }
    }
    let dme_grow = t4.elapsed();

    let t5 = Instant::now();
    unsafe {
        for _ in 0..GROW_CYCLES {
            let mut p = malloc(64 * 1024) as *mut u8;
            *p = 7;
            for step in 2..=24 {
                p = realloc(p as *mut c_void, step * 64 * 1024) as *mut u8;
                *p.add((step - 1) * 64 * 1024) = step as u8;
            }
            black_box(p);
            free(p as *mut c_void);
        }
    }
    let libc_grow = t5.elapsed();

    // 4. Multi-threaded 4-thread parallel alloc/free (250K ops per thread)
    const MT_OPS: usize = 250_000;
    let t6 = Instant::now();
    let hs: Vec<_> = (0..4)
        .map(|_| {
            thread::spawn(|| unsafe {
                let mut v = Vec::with_capacity(64);
                for i in 0..MT_OPS {
                    let sz = 32 + ((i * 29) & 511);
                    let p = dme_alloc(sz, AllocHint::General);
                    *p = i as u8;
                    v.push(p);
                    if v.len() == 64 {
                        for q in v.drain(..) {
                            dme_free(q);
                        }
                    }
                }
                for q in v.drain(..) {
                    dme_free(q);
                }
            })
        })
        .collect();
    for h in hs {
        h.join().unwrap();
    }
    let dme_mt = t6.elapsed();

    let t7 = Instant::now();
    let hs2: Vec<_> = (0..4)
        .map(|_| {
            thread::spawn(|| unsafe {
                let mut v = Vec::with_capacity(64);
                for i in 0..MT_OPS {
                    let sz = 32 + ((i * 29) & 511);
                    let p = malloc(sz) as *mut u8;
                    *p = i as u8;
                    v.push(p);
                    if v.len() == 64 {
                        for q in v.drain(..) {
                            free(q as *mut c_void);
                        }
                    }
                }
                for q in v.drain(..) {
                    free(q as *mut c_void);
                }
            })
        })
        .collect();
    for h in hs2 {
        h.join().unwrap();
    }
    let libc_mt = t7.elapsed();

    println!(
        "\n=== DME vs libc malloc (release) ===\n\
         1. Small 64B (2M alloc/free):  DME = {:>6.2} ms | libc = {:>6.2} ms | speedup = {:.2}x\n\
         2. Bursty mixed (819K ops):    DME = {:>6.2} ms | libc = {:>6.2} ms | speedup = {:.2}x\n\
         3. Large grow 64K->1.5M (200x):DME = {:>6.2} ms | libc = {:>6.2} ms | speedup = {:.2}x\n\
         4. 4-thread parallel (1M ops): DME = {:>6.2} ms | libc = {:>6.2} ms | speedup = {:.2}x",
        dme_small.as_secs_f64() * 1000.0,
        libc_small.as_secs_f64() * 1000.0,
        libc_small.as_secs_f64() / dme_small.as_secs_f64(),
        dme_burst.as_secs_f64() * 1000.0,
        libc_burst.as_secs_f64() * 1000.0,
        libc_burst.as_secs_f64() / dme_burst.as_secs_f64(),
        dme_grow.as_secs_f64() * 1000.0,
        libc_grow.as_secs_f64() * 1000.0,
        libc_grow.as_secs_f64() / dme_grow.as_secs_f64(),
        dme_mt.as_secs_f64() * 1000.0,
        libc_mt.as_secs_f64() * 1000.0,
        libc_mt.as_secs_f64() / dme_mt.as_secs_f64(),
    );
}
