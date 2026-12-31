//! Demantoid 100% Pure Rust Runtime (`demantoid-rt`)
//!
//! Exports the full C-ABI surface (`dm_*`) required by Demantoid's LLVM IR codegen and `std/`,
//! using zero C source code and zero external crates.io dependencies.
//!
//! # Safety
//!
//! All `pub unsafe extern "C" fn dm_*` symbols follow the C ABI contract expected by
//! `demantoid-codegen-llvm` and `std/`: non-null pointers must be valid, properly aligned
//! for their declared `#[repr(C)]` types, and live for the duration of the call.

#![allow(clippy::missing_safety_doc)]

pub mod alloc;
pub mod array;
pub mod cpu;
pub mod crypto;
pub mod dynlib;
pub mod fd_table;
pub mod ffi;
pub mod fs;
pub mod gpu;
pub mod io;
pub mod io_exec;
pub mod math;
pub mod mem;
pub mod mock;
pub mod net;
pub mod os;
pub mod proc;
pub mod sandbox;
pub mod shared;
pub mod string;
pub mod sync;
pub mod sys;
pub mod time;

#[cfg(test)]
mod tests {
    use core::ffi::{c_char, c_void};
    use core::mem::{align_of, offset_of, size_of};
    use core::ptr;
    use core::sync::atomic::{AtomicI64, Ordering};
    use std::thread;

    use crate::array::*;
    use crate::cpu::*;
    use crate::crypto::*;
    use crate::ffi::*;
    use crate::fs::*;
    use crate::math::*;
    use crate::mem::*;
    use crate::net::*;
    use crate::os::*;
    use crate::proc::*;
    use crate::string::*;
    use crate::sync::*;
    use crate::sys::*;
    use crate::time::*;

    fn mk_dmstr(s: &str) -> DmStr {
        DmStr {
            ptr: s.as_ptr(),
            len: s.len(),
        }
    }

    #[test]
    fn test_abi_layouts() {
        let ptr_sz = size_of::<*const u8>();
        assert_eq!(size_of::<DmString>(), ptr_sz * 3);
        assert_eq!(align_of::<DmString>(), align_of::<usize>());
        #[cfg(target_pointer_width = "64")]
        assert_eq!(size_of::<DmString>(), 24);
        assert_eq!(size_of::<DmStr>(), ptr_sz * 2);
        assert_eq!(offset_of!(DmStr, ptr), 0);
        assert_eq!(offset_of!(DmStr, len), ptr_sz);

        assert_eq!(size_of::<DmArray>(), ptr_sz * 4);
        assert_eq!(offset_of!(DmArray, data), 0);
        assert_eq!(offset_of!(DmArray, len), ptr_sz);
        assert_eq!(offset_of!(DmArray, cap), ptr_sz * 2);
        assert_eq!(offset_of!(DmArray, elem_size), ptr_sz * 3);

        assert_eq!(size_of::<DmHandle>(), 8);
        assert_eq!(offset_of!(DmHandle, idx), 0);
        assert_eq!(offset_of!(DmHandle, gen), 4);

        assert_eq!(size_of::<DmPool>(), ptr_sz * 5);
        assert_eq!(align_of::<DmRegionChunk>(), align_of::<usize>());
    }

    #[test]
    fn test_strings_sso_and_heap_and_clone() {
        unsafe {
            // SSO string (<= 23 bytes on 64-bit)
            let short = "hello demantoid";
            let mut s1 = dm_string_from_bytes(short.as_ptr() as *const c_char, short.len());
            assert!(s1.raw[DM_SSO_MAX] <= DM_SSO_MAX as u8);
            let v1 = dm_string_as_str(&s1);
            assert_eq!(v1.as_slice(), short.as_bytes());
            assert_eq!(*dm_string_as_cstr(&s1).add(short.len()), 0);
            dm_string_drop(&mut s1);

            // Heap string (> 23 bytes)
            let long = "this string is definitely longer than twenty-three bytes for heap Arc";
            let mut s2 = dm_string_from_bytes(long.as_ptr() as *const c_char, long.len());
            assert_eq!(s2.raw[DM_SSO_MAX], DM_TAG_HEAP);
            let mut s2_clone = dm_string_clone(&s2);
            assert_eq!(dm_string_as_str(&s2_clone).as_slice(), long.as_bytes());
            dm_string_drop(&mut s2);
            // Clone still valid after original dropped
            assert_eq!(dm_string_as_str(&s2_clone).as_slice(), long.as_bytes());
            dm_string_drop(&mut s2_clone);

            // Upcase / downcase / concat / trim / parse
            let up = dm_str_upcase(mk_dmstr("Abc_123"));
            assert_eq!(dm_string_as_str(&up).as_slice(), b"ABC_123");
            let mut up_m = up;
            dm_string_drop(&mut up_m);

            assert_eq!(dm_str_parse_i64(mk_dmstr("  -1_024  ")), -1024);
            let f = mk_dmstr("  12.34_56 ");
            assert!((dm_rt_str_parse_f64(&f) - 12.3456).abs() < 1e-9);
            // Multi-byte UTF-8 suffix must not panic on non-char boundary
            let f_utf8 = mk_dmstr("1.5€");
            assert!((dm_rt_str_parse_f64(&f_utf8) - 1.5).abs() < 1e-9);
            assert_eq!(dm_rt_str_parse_f64(ptr::null()), 0.0);
        }
    }

    #[test]
    fn test_runtime_safety_regressions() {
        unsafe {
            // Self-aliasing dm_array_push across grow
            let mut arr = dm_array_new(size_of::<i64>());
            let first_val: i64 = 42;
            dm_array_push(&mut arr, &first_val as *const i64 as *const c_void);
            for _ in 0..32 {
                let p0 = dm_array_get_ptr(&arr, 0);
                dm_array_push(&mut arr, p0);
            }
            assert_eq!(dm_array_len(&arr), 33);
            assert_eq!(*(dm_array_get_ptr(&arr, 32) as *const i64), 42);
            dm_array_free(&mut arr);

            // Self-aliasing dm_rt_string_push_str across grow
            let mut sb = DmString::empty();
            dm_rt_string_new(&mut sb);
            let seed = mk_dmstr("abcd");
            dm_rt_string_push_str(&mut sb, &seed);
            for _ in 0..5 {
                let cur = dm_string_as_str(&sb);
                dm_rt_string_push_str(&mut sb, &cur);
            }
            let view = dm_string_as_str(&sb);
            assert_eq!(view.len, 128);
            assert!(view.as_slice().starts_with(b"abcdabcd"));
            dm_string_drop(&mut sb);

            // DmPool 16-byte alignment for 16B / SIMD elements
            let mut pool16 = dm_pool_new(16);
            let elem = [0xAAu8; 16];
            let h = dm_pool_insert(&mut pool16, elem.as_ptr() as *const c_void);
            let p = dm_pool_get_ptr(&pool16, h) as usize;
            assert_eq!(p % 16, 0);
            dm_pool_free(&mut pool16);

            // UDP negative fd must return -EBADF without UB
            let host = mk_dmstr("127.0.0.1");
            assert!(dm_net_udp_send_to(-1, b"x".as_ptr() as *const c_void, 1, &host, 12345) < 0);
            let mut ubuf = [0u8; 8];
            let mut ip = DmString::empty();
            let mut port = 0i32;
            assert!(
                dm_net_udp_recv_from(-1, ubuf.as_mut_ptr() as *mut c_void, 8, &mut ip, &mut port)
                    < 0
            );
            dm_string_drop(&mut ip);

            // 64-bit PID truncation must be rejected with -EINVAL (never signal 0 or -1)
            assert!(dm_proc_kill(0x1_0000_0000, 0) < 0);
            assert!(dm_proc_kill(0x1_FFFF_FFFF, 0) < 0);
            assert!(dm_sig_send(0x1_0000_0000, 0) < 0);

            // Temp prefix path traversal must be rejected
            let mut tpath = DmString::empty();
            let bad_pref = mk_dmstr("../escape_");
            assert!(dm_fs_mkstemp(&mut tpath, &bad_pref) < 0);
            assert!(dm_fs_mkdtemp(&mut tpath, &bad_pref) < 0);
            dm_string_drop(&mut tpath);

            // DmCond notify_all clears stale pending_ones
            let mu = dm_sync_mutex_new();
            let cv = dm_sync_cond_new();
            dm_sync_cond_notify_one(cv);
            dm_sync_cond_notify_all(cv);
            dm_sync_mutex_lock(mu);
            assert!(!dm_sync_cond_wait_timeout_ms(cv, mu, 5));
            dm_sync_mutex_unlock(mu);
            dm_sync_cond_free(cv);
            dm_sync_mutex_free(mu);

            // dm_string_from_static(null, 5) forces len = 0
            let s_null = dm_string_from_static(ptr::null(), 5);
            assert_eq!(dm_string_as_str(&s_null).len, 0);
            assert!(!dm_str_starts_with(
                mk_dmstr("abc"),
                DmStr {
                    ptr: ptr::null(),
                    len: 1
                }
            ));
        }
    }

    #[test]
    fn test_string_builder_sso_and_heap_in_place() {
        unsafe {
            let mut buf = DmString::empty();
            dm_rt_string_with_capacity(&mut buf, 64);
            let orig_ptr = dm_string_as_str(&buf).ptr;
            let p1 = mk_dmstr("value=");
            let p2 = mk_dmstr(", ok=");
            let p3 = mk_dmstr(", extra_padding_for_heap_string");
            dm_rt_string_push_str(&mut buf, &p1);
            dm_rt_string_push_i64(&mut buf, -42);
            dm_rt_string_push_str(&mut buf, &p2);
            dm_rt_string_push_bool(&mut buf, 1);
            dm_rt_string_push_str(&mut buf, &p3);
            assert_eq!(buf.raw[DM_SSO_MAX], DM_TAG_HEAP);
            let view = dm_string_as_str(&buf);
            // Preallocated unique Heap stays in-place without realloc!
            assert_eq!(view.ptr, orig_ptr);
            assert_eq!(
                view.as_slice(),
                b"value=-42, ok=true, extra_padding_for_heap_string"
            );
            dm_string_drop(&mut buf);

            // Short String builder stays SSO with zero heap allocations
            let mut short_buf = DmString::empty();
            dm_rt_string_new(&mut short_buf);
            dm_rt_string_push_u64(&mut short_buf, 98765);
            assert!(short_buf.raw[DM_SSO_MAX] <= DM_SSO_MAX as u8);
            assert_eq!(dm_string_as_str(&short_buf).as_slice(), b"98765");
            dm_string_drop(&mut short_buf);
        }
    }

    #[test]
    fn test_array_pool_region() {
        unsafe {
            // DmArray
            let mut arr = dm_array_new(size_of::<i64>());
            for i in 0..20i64 {
                dm_array_push(&mut arr, &i as *const i64 as *const c_void);
            }
            assert_eq!(dm_array_len(&arr), 20);
            dm_array_reverse(&mut arr);
            let first = *(dm_array_get_ptr(&arr, 0) as *const i64);
            assert_eq!(first, 19);
            let mut popped = 0i64;
            assert!(dm_array_pop(&mut arr, &mut popped as *mut i64 as *mut c_void));
            assert_eq!(popped, 0);
            dm_array_free(&mut arr);

            // DmPool
            let mut pool = dm_pool_new(size_of::<i64>());
            let v1: i64 = 111;
            let v2: i64 = 222;
            let h1 = dm_pool_insert(&mut pool, &v1 as *const i64 as *const c_void);
            let h2 = dm_pool_insert(&mut pool, &v2 as *const i64 as *const c_void);
            assert_eq!(dm_pool_len(&pool), 2);
            assert_eq!(*(dm_pool_get_ptr(&pool, h1) as *const i64), 111);
            assert!(dm_pool_remove(&mut pool, h1));
            assert!(!dm_pool_contains(&pool, h1));
            assert!(dm_pool_contains(&pool, h2));
            let v3: i64 = 333;
            let h3 = dm_pool_insert(&mut pool, &v3 as *const i64 as *const c_void);
            assert_eq!(h3.idx, h1.idx);
            assert_ne!(h3.gen, h1.gen);
            assert!(!dm_pool_contains(&pool, h1));
            dm_pool_free(&mut pool);

            // DmRegion
            let reg = dm_region_new(4096);
            let p = dm_region_alloc(reg, 128, 32);
            assert_eq!((p as usize) % 32, 0);
            let rs = dm_region_alloc_string(reg, mk_dmstr("arena string"));
            assert_eq!(rs.raw[DM_SSO_MAX], DM_TAG_REGION);
            assert_eq!(dm_string_as_str(&rs).as_slice(), b"arena string");
            assert!(dm_region_used(reg) >= 128 + 13);
            dm_region_free(reg);
        }
    }

    #[test]
    fn test_sync_mutex_cond_rwlock_channel_par() {
        unsafe {
            // Mutex + Condvar with monotonic timeout + notification
            let mu = dm_sync_mutex_new();
            let cv = dm_sync_cond_new();
            dm_sync_mutex_lock(mu);
            let timed_out = dm_sync_cond_wait_timeout_ms(cv, mu, 10);
            assert!(!timed_out);
            dm_sync_mutex_unlock(mu);

            let mu_addr = mu as usize;
            let cv_addr = cv as usize;
            let t = thread::spawn(move || {
                dm_rt_sleep_ns(15_000_000);
                dm_sync_mutex_lock(mu_addr as *mut c_void);
                dm_sync_cond_notify_one(cv_addr as *mut c_void);
                dm_sync_mutex_unlock(mu_addr as *mut c_void);
            });
            dm_sync_mutex_lock(mu);
            let woken = dm_sync_cond_wait_timeout_ms(cv, mu, 2000);
            assert!(woken);
            dm_sync_mutex_unlock(mu);
            t.join().unwrap();
            dm_sync_cond_free(cv);
            dm_sync_mutex_free(mu);

            // RwLock
            let rw = dm_sync_rwlock_new();
            assert!(dm_sync_rwlock_try_read_lock(rw));
            assert!(dm_sync_rwlock_try_read_lock(rw));
            assert!(!dm_sync_rwlock_try_write_lock(rw));
            dm_sync_rwlock_unlock(rw);
            dm_sync_rwlock_unlock(rw);
            assert!(dm_sync_rwlock_try_write_lock(rw));
            assert!(!dm_sync_rwlock_try_read_lock(rw));
            dm_sync_rwlock_unlock(rw);
            dm_sync_rwlock_free(rw);

            // Bounded Channel
            let ch = dm_chan_i64_new(2);
            assert_eq!(dm_chan_i64_try_send(ch, 10), 0);
            assert_eq!(dm_chan_i64_try_send(ch, 20), 0);
            assert_eq!(dm_chan_i64_try_send(ch, 30), 1); // full
            let mut v = 0i64;
            assert_eq!(dm_chan_i64_recv(ch, &mut v), 0);
            assert_eq!(v, 10);
            dm_chan_i64_close(ch);
            assert_eq!(dm_chan_i64_recv(ch, &mut v), 0);
            assert_eq!(v, 20);
            assert_eq!(dm_chan_i64_recv(ch, &mut v), -1); // closed & empty
            dm_chan_i64_free(ch);

            // Parallel reduce
            extern "C" fn sum_chunk(lo: i64, hi: i64, _ctx: *mut c_void) -> i64 {
                (lo..hi).sum()
            }
            let total = dm_par_reduce_i64(
                0,
                1000,
                64,
                0,
                Some(sum_chunk),
                Some(dm_combine_add_i64),
                ptr::null_mut(),
            );
            assert_eq!(total, (0..1000i64).sum::<i64>());

            // Parallel for
            extern "C" fn add_chunk(lo: i64, hi: i64, ctx: *mut c_void) {
                let acc = unsafe { &*(ctx as *const AtomicI64) };
                acc.fetch_add(hi - lo, Ordering::Relaxed);
            }
            let counter = AtomicI64::new(0);
            dm_par_for(
                0,
                10_000,
                128,
                Some(add_chunk),
                &counter as *const AtomicI64 as *mut c_void,
            );
            assert_eq!(counter.load(Ordering::SeqCst), 10_000);
        }
    }

    #[test]
    fn test_tcp_loopback() {
        unsafe {
            let host = mk_dmstr("127.0.0.1");
            let lfd = dm_net_tcp_listen(&host, 0, 16);
            assert!(lfd >= 0, "listen failed: {lfd}");
            let port = dm_net_tcp_local_port(lfd);
            assert!(port > 0);

            let server = thread::spawn(move || {
                let mut peer_ip = DmString::empty();
                let mut peer_port = 0i32;
                let cfd = dm_net_tcp_accept(lfd, &mut peer_ip, &mut peer_port);
                assert!(cfd >= 0);
                assert_eq!(dm_string_as_str(&peer_ip).as_slice(), b"127.0.0.1");
                dm_string_drop(&mut peer_ip);
                let mut buf = [0u8; 32];
                let n = dm_net_read(cfd, buf.as_mut_ptr() as *mut c_void, 32);
                assert_eq!(n, 4);
                assert_eq!(&buf[..4], b"ping");
                let w = dm_net_write(cfd, b"pong".as_ptr() as *const c_void, 4);
                assert_eq!(w, 4);
                dm_net_close(cfd);
                dm_net_close(lfd);
            });

            let cfd = dm_net_tcp_connect(&host, port, 2000);
            assert!(cfd >= 0, "connect failed: {cfd}");
            assert_eq!(dm_net_set_nodelay(cfd, 1), 0);
            assert_eq!(dm_net_set_keepalive(cfd, 1), 0);
            assert_eq!(dm_fs_write(cfd, b"ping".as_ptr() as *const c_void, 4), 4);
            let mut resp = [0u8; 16];
            let r = dm_fs_read(cfd, resp.as_mut_ptr() as *mut c_void, 16);
            assert_eq!(r, 4);
            assert_eq!(&resp[..4], b"pong");
            dm_fs_close(cfd);
            server.join().unwrap();
        }
    }

    #[test]
    fn test_fs_and_mkstemp_and_fstat() {
        unsafe {
            let pref = mk_dmstr("dm_rt_test_");
            let mut path = DmString::empty();
            let fd = dm_fs_mkstemp(&mut path, &pref);
            assert!(fd >= 0);
            let payload = b"demantoid-rust-rt";
            assert_eq!(
                dm_fs_write(fd, payload.as_ptr() as *const c_void, payload.len() as i64),
                payload.len() as i64
            );
            assert_eq!(dm_fs_flush(fd), 0);

            let mut stat_arr = dm_array_new(size_of::<i64>());
            assert_eq!(dm_fs_fstat(fd, &mut stat_arr), 0);
            assert_eq!(dm_array_len(&stat_arr), 8);
            assert_eq!(*(dm_array_get_ptr(&stat_arr, 0) as *const i64), 1); // regular file
            assert_eq!(
                *(dm_array_get_ptr(&stat_arr, 1) as *const i64),
                payload.len() as i64
            );
            dm_array_free(&mut stat_arr);

            assert_eq!(dm_fs_seek(fd, 0, 0), 0);
            let mut readback = [0u8; 32];
            let n = dm_fs_read(fd, readback.as_mut_ptr() as *mut c_void, 32);
            assert_eq!(n, payload.len() as i64);
            assert_eq!(&readback[..payload.len()], payload);
            assert_eq!(dm_fs_close(fd), 0);

            let pview = dm_string_as_str(&path);
            assert_eq!(dm_rt_file_exists(&pview), 1);
            assert_eq!(dm_rt_file_remove(&pview), 1);
            assert_eq!(dm_rt_file_exists(&pview), 0);
            dm_string_drop(&mut path);
        }
    }

    #[test]
    fn test_proc_run_with_env_kv() {
        unsafe {
            #[cfg(unix)]
            let (prog_s, arg_list) = ("/bin/sh", ["-c", "printf '%s' \"$DM_TEST_ENV\""]);
            #[cfg(windows)]
            let (prog_s, arg_list) = ("cmd", ["/C", "echo %DM_TEST_ENV%"]);

            let prog = mk_dmstr(prog_s);
            let mut args = dm_array_new(size_of::<DmString>());
            for a in arg_list {
                let ds = dm_string_from_bytes(a.as_ptr() as *const c_char, a.len());
                dm_array_push(&mut args, &ds as *const DmString as *const c_void);
            }
            let mut env_kv = dm_array_new(size_of::<DmString>());
            let kv = dm_string_from_bytes(
                b"DM_TEST_ENV=rust_rt_ok".as_ptr() as *const c_char,
                22,
            );
            dm_array_push(&mut env_kv, &kv as *const DmString as *const c_void);

            let mut out_stdout = DmString::empty();
            let mut out_stderr = DmString::empty();
            let mut exit_code = -1i32;
            let rc = dm_proc_run(
                &prog,
                &args,
                ptr::null(),
                &env_kv,
                ptr::null(),
                5000,
                &mut out_stdout,
                &mut out_stderr,
                &mut exit_code,
            );
            assert_eq!(rc, 0);
            assert_eq!(exit_code, 0);
            assert!(
                core::str::from_utf8(dm_string_as_str(&out_stdout).as_slice())
                    .unwrap()
                    .contains("rust_rt_ok")
            );

            for i in 0..dm_array_len(&args) {
                dm_string_drop(dm_array_get_ptr(&args, i) as *mut DmString);
            }
            dm_array_free(&mut args);
            for i in 0..dm_array_len(&env_kv) {
                dm_string_drop(dm_array_get_ptr(&env_kv, i) as *mut DmString);
            }
            dm_array_free(&mut env_kv);
            dm_string_drop(&mut out_stdout);
            dm_string_drop(&mut out_stderr);
        }
    }

    #[test]
    fn test_proc_spawn_env_passes_custom_env() {
        unsafe {
            #[cfg(unix)]
            let (prog_s, arg_list) = ("/bin/sh", ["-c", "printf '%s' \"$DM_SPAWN_ENV\""]);
            #[cfg(windows)]
            let (prog_s, arg_list) = ("cmd", ["/C", "echo %DM_SPAWN_ENV%"]);

            let prog = mk_dmstr(prog_s);
            let mut args = dm_array_new(size_of::<DmString>());
            for a in arg_list {
                let ds = dm_string_from_bytes(a.as_ptr() as *const c_char, a.len());
                dm_array_push(&mut args, &ds as *const DmString as *const c_void);
            }
            let mut env_kv = dm_array_new(size_of::<DmString>());
            let kv = dm_string_from_bytes(
                b"DM_SPAWN_ENV=spawn_env_works".as_ptr() as *const c_char,
                28,
            );
            dm_array_push(&mut env_kv, &kv as *const DmString as *const c_void);

            let mut pid = -1i64;
            let mut out_fd = -1i32;
            let rc = dm_proc_spawn_env(
                &prog,
                &args,
                ptr::null(),
                &env_kv,
                0,
                1,
                0,
                &mut pid,
                ptr::null_mut(),
                &mut out_fd,
                ptr::null_mut(),
            );
            assert_eq!(rc, 0);
            assert!(pid > 0 && out_fd >= 0);

            let mut buf = [0u8; 64];
            let n = dm_fs_read(out_fd, buf.as_mut_ptr() as *mut c_void, 64);
            assert!(n > 0);
            assert!(core::str::from_utf8(&buf[..n as usize])
                .unwrap()
                .contains("spawn_env_works"));
            dm_fs_close(out_fd);

            let mut exit_code = -1i32;
            assert_eq!(dm_proc_wait(pid, 0, &mut exit_code), 1);
            assert_eq!(exit_code, 0);

            for i in 0..dm_array_len(&args) {
                dm_string_drop(dm_array_get_ptr(&args, i) as *mut DmString);
            }
            dm_array_free(&mut args);
            for i in 0..dm_array_len(&env_kv) {
                dm_string_drop(dm_array_get_ptr(&env_kv, i) as *mut DmString);
            }
            dm_array_free(&mut env_kv);
        }
    }

    #[test]
    fn test_csprng_and_crypto_and_ffi_and_env_all() {
        unsafe {
            let mut buf = [0u8; 32];
            assert_eq!(dm_sys_csprng_fill(buf.as_mut_ptr() as *mut c_void, 32), 0);
            assert!(buf.iter().any(|&b| b != 0));
            let r1 = dm_sys_csprng_u64();
            let r2 = dm_sys_csprng_u64();
            assert_ne!(r1, r2);

            // Constant-time eq & zeroize
            let s1 = mk_dmstr("secret-token-123");
            let s2 = mk_dmstr("secret-token-123");
            let s3 = mk_dmstr("secret-token-124");
            assert!(dm_crypto_ct_eq(&s1, &s2));
            assert!(!dm_crypto_ct_eq(&s1, &s3));

            let mut secret = *b"super-secret-key";
            dm_crypto_zeroize(secret.as_mut_ptr() as *mut c_void, secret.len() as i64);
            assert!(secret.iter().all(|&b| b == 0));

            // FFI helpers
            let mem = dm_rt_ffi_alloc(16);
            assert!(!mem.is_null());
            dm_rt_ffi_write_u64(mem, 0, 0x0102_0304_0506_0708);
            assert_eq!(dm_rt_ffi_read_u64(mem, 0), 0x0102_0304_0506_0708);
            let addr = dm_rt_ffi_ptr_to_u64(mem);
            assert_eq!(dm_rt_ffi_u64_to_ptr(addr), mem);
            dm_rt_ffi_free(mem);

            // Env all
            let k = mk_dmstr("DM_RT_ENV_ALL_TEST");
            let v = mk_dmstr("present_123");
            assert_eq!(dm_os_env_set(&k, &v), 0);
            let mut keys = dm_array_new(size_of::<DmString>());
            let mut vals = dm_array_new(size_of::<DmString>());
            assert_eq!(dm_os_env_all(&mut keys, &mut vals), 0);
            assert_eq!(dm_array_len(&keys), dm_array_len(&vals));
            let mut found = false;
            for i in 0..dm_array_len(&keys) {
                let ks = dm_array_get_ptr(&keys, i) as *mut DmString;
                let vs = dm_array_get_ptr(&vals, i) as *mut DmString;
                if dm_string_as_str(ks).as_slice() == b"DM_RT_ENV_ALL_TEST"
                    && dm_string_as_str(vs).as_slice() == b"present_123"
                {
                    found = true;
                }
                dm_string_drop(ks);
                dm_string_drop(vs);
            }
            assert!(found);
            dm_array_free(&mut keys);
            dm_array_free(&mut vals);
            assert_eq!(dm_os_env_remove(&k), 0);
        }
    }

    #[test]
    fn test_time_and_math_format() {
        assert!(dm_rt_time_now_ms() > 1_700_000_000_000);
        let t1 = dm_rt_time_monotonic_ns();
        let t2 = dm_rt_time_monotonic_ns();
        assert!(t1 > 0 && t2 >= t1);
        assert_eq!(format_f64_g6(1.5), "1.5");
        assert_eq!(format_f64_g6(100.0), "100");
        assert_eq!(format_f64_g6(0.0), "0");
        assert_eq!(format_f64_g6(1234567.0), "1.23457e+06");
        assert_eq!(dm_u32_bswap(0x12345678), 0x78563412);
        assert_eq!(dm_u64_popcount(0xF0F0_F0F0_0000_0001), 17);
        unsafe {
            let mut tz = DmString::empty();
            assert_eq!(dm_os_tz_name(&mut tz, 1_700_000_000), 0);
            assert!(dm_string_as_str(&tz).len > 0);
            dm_string_drop(&mut tz);
            let off = dm_os_tz_offset_secs(1_700_000_000);
            assert!((-14 * 3600..=14 * 3600).contains(&off));
        }
    }

    #[test]
    fn test_udp_and_dns_and_pipe_poll() {
        unsafe {
            // UDP loopback
            let host = mk_dmstr("127.0.0.1");
            let sfd = dm_net_udp_bind(&host, 0);
            assert!(sfd >= 0);
            let sport = dm_net_tcp_local_port(sfd);
            assert!(sport > 0);
            let cfd = dm_net_udp_bind(&host, 0);
            assert!(cfd >= 0);
            assert_eq!(
                dm_net_udp_send_to(cfd, b"udp!".as_ptr() as *const c_void, 4, &host, sport),
                4
            );
            let mut buf = [0u8; 16];
            let mut from_ip = DmString::empty();
            let mut from_port = 0i32;
            let n = dm_net_udp_recv_from(
                sfd,
                buf.as_mut_ptr() as *mut c_void,
                16,
                &mut from_ip,
                &mut from_port,
            );
            assert_eq!(n, 4);
            assert_eq!(&buf[..4], b"udp!");
            assert_eq!(dm_string_as_str(&from_ip).as_slice(), b"127.0.0.1");
            dm_string_drop(&mut from_ip);
            dm_net_close(cfd);
            dm_net_close(sfd);

            // DNS lookup localhost
            let mut ips = dm_array_new(size_of::<DmString>());
            let lh = mk_dmstr("localhost");
            assert_eq!(dm_net_dns_lookup(&mut ips, &lh), 0);
            assert!(dm_array_len(&ips) >= 1);
            for i in 0..dm_array_len(&ips) {
                dm_string_drop(dm_array_get_ptr(&ips, i) as *mut DmString);
            }
            dm_array_free(&mut ips);

            // Pipe + poll
            let mut rfd = -1i32;
            let mut wfd = -1i32;
            assert_eq!(dm_sys_pipe(&mut rfd, &mut wfd), 0);
            assert_eq!(dm_fs_write(wfd, b"hi".as_ptr() as *const c_void, 2), 2);
            #[cfg(unix)]
            {
                let rev = dm_sys_poll_fd(rfd, 1, 500);
                assert_eq!(rev & 1, 1);
                let fds = [rfd];
                let evs = [1i16];
                let mut revs = [0i16];
                assert_eq!(dm_sys_poll_many(fds.as_ptr(), evs.as_ptr(), revs.as_mut_ptr(), 1, 500), 1);
                assert_eq!(revs[0] & 1, 1);
            }
            let mut pbuf = [0u8; 8];
            assert_eq!(dm_fs_read(rfd, pbuf.as_mut_ptr() as *mut c_void, 8), 2);
            assert_eq!(&pbuf[..2], b"hi");
            dm_fs_close(rfd);
            dm_fs_close(wfd);
        }
    }

    #[test]
    fn test_atomics_task_and_string_channel() {
        unsafe {
            let a = dm_atomic_i64_new(10);
            assert_eq!(dm_atomic_i64_fetch_add(a, 5, 4), 10);
            assert_eq!(dm_atomic_i64_load(a, 1), 15);
            assert!(dm_atomic_i64_cas(a, 15, 42, 3));
            assert!(!dm_atomic_i64_cas(a, 15, 99, 3));
            assert_eq!(dm_atomic_i64_swap(a, 100, 4), 42);
            dm_atomic_fence(4);
            dm_atomic_i64_free(a);

            // DmTask
            extern "C" fn task_fn(ctx: *mut c_void) -> *mut c_void {
                let p = unsafe { &*(ctx as *const AtomicI64) };
                p.store(777, Ordering::SeqCst);
                ptr::null_mut()
            }
            let out = AtomicI64::new(0);
            let t = dm_task_spawn(Some(task_fn), &out as *const AtomicI64 as *mut c_void);
            dm_task_join(t);
            assert_eq!(out.load(Ordering::SeqCst), 777);

            // String channel (both SSO and Heap strings)
            let ch = dm_chan_str_new(4);
            let s1 = mk_dmstr("short");
            let s2 = mk_dmstr("a heap-allocated string longer than twenty-three bytes");
            assert_eq!(dm_chan_str_send(ch, &s1), 0);
            assert_eq!(dm_chan_str_send(ch, &s2), 0);
            assert_eq!(dm_chan_str_len(ch), 2);
            let mut r1 = DmString::empty();
            let mut r2 = DmString::empty();
            assert_eq!(dm_chan_str_recv(ch, &mut r1), 0);
            assert_eq!(dm_chan_str_recv(ch, &mut r2), 0);
            assert_eq!(dm_string_as_str(&r1).as_slice(), b"short");
            assert_eq!(
                dm_string_as_str(&r2).as_slice(),
                b"a heap-allocated string longer than twenty-three bytes"
            );
            dm_string_drop(&mut r1);
            dm_string_drop(&mut r2);
            dm_chan_str_close(ch);
            assert!(dm_chan_str_is_closed(ch));
            dm_chan_str_free(ch);
        }
    }

    #[cfg(unix)]
    #[test]
    fn test_unix_signals_mmap_proc_spawn_and_linux_syscalls() {
        unsafe {
            // Signal install (SIGUSR1 = 10 on Linux, 30 on macOS/BSD)
            #[cfg(target_os = "linux")]
            let sig = 10;
            #[cfg(not(target_os = "linux"))]
            let sig = 30;
            assert_eq!(dm_sig_install_flag(sig), 0);
            dm_sig_clear_flag(sig);
            assert!(!dm_sig_check_flag(sig));
            assert_eq!(dm_sig_send(dm_os_pid(), sig), 0);
            for _ in 0..200 {
                if dm_sig_check_flag(sig) {
                    break;
                }
                dm_rt_sleep_ns(1_000_000);
            }
            assert!(dm_sig_check_flag(sig));
            assert!(dm_sig_take_flag(sig));
            assert!(!dm_sig_check_flag(sig));

            // mmap / mprotect / madvise / munmap
            let page = dm_os_page_size();
            let mem = dm_sys_mmap(page, 1 | 2, 2 | 4, -1, 0);
            assert!(!mem.is_null());
            *(mem as *mut u8) = 0xAB;
            assert_eq!(*(mem as *const u8), 0xAB);
            assert_eq!(dm_sys_madvise_dontneed(mem, page), 0);
            assert_eq!(dm_sys_mprotect(mem, page, 1), 0);
            assert_eq!(dm_sys_munmap(mem, page), 0);

            // proc_spawn + wait
            let prog = mk_dmstr("/bin/sh");
            let mut args = dm_array_new(size_of::<DmString>());
            for a in ["-c", "echo spawned_ok"] {
                let ds = dm_string_from_bytes(a.as_ptr() as *const c_char, a.len());
                dm_array_push(&mut args, &ds as *const DmString as *const c_void);
            }
            let mut pid = -1i64;
            let mut out_fd = -1i32;
            assert_eq!(
                dm_proc_spawn(
                    &prog,
                    &args,
                    ptr::null(),
                    0,
                    1,
                    0,
                    &mut pid,
                    ptr::null_mut(),
                    &mut out_fd,
                    ptr::null_mut()
                ),
                0
            );
            assert!(pid > 0 && out_fd >= 0);
            let mut buf = [0u8; 64];
            let n = dm_fs_read(out_fd, buf.as_mut_ptr() as *mut c_void, 64);
            assert!(n > 0);
            assert!(core::str::from_utf8(&buf[..n as usize])
                .unwrap()
                .contains("spawned_ok"));
            dm_fs_close(out_fd);
            let mut exit_code = -1i32;
            assert_eq!(dm_proc_wait(pid, 0, &mut exit_code), 1);
            assert_eq!(exit_code, 0);
            for i in 0..dm_array_len(&args) {
                dm_string_drop(dm_array_get_ptr(&args, i) as *mut DmString);
            }
            dm_array_free(&mut args);

            // Linux-specific eventfd + memfd_create
            #[cfg(target_os = "linux")]
            {
                let efd = dm_sys_eventfd(3, 1 | 2);
                assert!(efd >= 0);
                let mut val = 0u64;
                assert_eq!(dm_fs_read(efd, &mut val as *mut u64 as *mut c_void, 8), 8);
                assert_eq!(val, 3);
                dm_fs_close(efd);

                let mfd = dm_sys_memfd_create(c"dm_test".as_ptr(), 1);
                assert!(mfd >= 0);
                assert_eq!(dm_fs_write(mfd, b"memfd".as_ptr() as *const c_void, 5), 5);
                dm_fs_close(mfd);
            }
        }
    }

    #[test]
    fn test_cpu_features_and_i128_formatting() {
        unsafe {
            let mask = dm_cpu_feature_mask();
            #[cfg(target_arch = "x86_64")]
            {
                assert_ne!(mask & CPU_FEAT_X86_SSE2, 0);
                let sse2 = mk_dmstr("sse2");
                assert!(dm_cpu_has_feature(&sse2));
                assert!(dm_cpu_mask_matches(CPU_FEAT_X86_SSE2));
            }
            #[cfg(target_arch = "aarch64")]
            {
                assert_ne!(mask & CPU_FEAT_ARM_NEON, 0);
                let neon = mk_dmstr("neon");
                assert!(dm_cpu_has_feature(&neon));
                assert!(dm_cpu_mask_matches(CPU_FEAT_ARM_NEON));
            }
            let bogus = mk_dmstr("definitely_not_a_cpu_feature");
            assert!(!dm_cpu_has_feature(&bogus));
            let c0 = dm_cpu_cycles();
            dm_cpu_spin_hint();
            let c1 = dm_cpu_cycles();
            assert!(c1 >= c0);

            // Non-temporal streaming copy >= 256B
            let src: Vec<u8> = (0..512).map(|i| (i * 13 % 251) as u8).collect();
            let mut dst = vec![0u8; 512];
            dm_mem_stream_copy(dst.as_mut_ptr(), src.as_ptr(), src.len());
            assert_eq!(dst, src);

            // 128-bit integer decimal formatting (MIN, MAX, U128::MAX)
            let mut s = DmString::empty();
            dm_rt_string_new(&mut s);
            dm_rt_string_push_i128(&mut s, 0, i64::MIN); // i128::MIN
            dm_rt_string_push_byte(&mut s, b',');
            dm_rt_string_push_u128(&mut s, u64::MAX, u64::MAX); // u128::MAX
            let view = dm_string_as_str(&s);
            let got = core::str::from_utf8(core::slice::from_raw_parts(view.ptr, view.len)).unwrap();
            assert_eq!(
                got,
                "-170141183460469231731687303715884105728,340282366920938463463374607431768211455"
            );
            dm_string_drop(&mut s);
        }
    }

    #[test]
    fn test_panic_oob_and_contract_fail_at_exit_101() {
        use crate::io::{dm_rt_contract_fail_at, dm_rt_oob_abort_at, dm_rt_panic_at};

        if let Ok(mode) = std::env::var("DM_RT_PANIC_CHILD") {
            unsafe {
                match mode.as_str() {
                    "1" => {
                        let msg = mk_dmstr("boom");
                        dm_rt_panic_at(&msg, c"app.dm".as_ptr(), 42);
                    }
                    "2" => {
                        dm_rt_oob_abort_at(5, 3, c"vec.dm".as_ptr(), 19);
                    }
                    "3" => {
                        dm_rt_contract_fail_at(
                            c"requires".as_ptr(),
                            c"amount > 0".as_ptr(),
                            c"bank.dm".as_ptr(),
                            12,
                        );
                    }
                    _ => unreachable!("unexpected DM_RT_PANIC_CHILD={mode}"),
                }
            }
        }

        let exe = std::env::current_exe().expect("current_exe");
        let run_case = |mode: &str, backtrace: bool| -> (Option<i32>, String) {
            let mut cmd = std::process::Command::new(&exe);
            cmd.args([
                "--exact",
                "tests::test_panic_oob_and_contract_fail_at_exit_101",
                "--nocapture",
            ])
            .env("DM_RT_PANIC_CHILD", mode);
            if backtrace {
                cmd.env("DM_BACKTRACE", "1");
            } else {
                cmd.env_remove("DM_BACKTRACE");
            }
            let out = cmd.output().expect("spawn child test");
            (out.status.code(), String::from_utf8_lossy(&out.stderr).into_owned())
        };

        let (code1, err1) = run_case("1", false);
        assert_eq!(code1, Some(101));
        assert!(err1.contains("panic at app.dm:42: boom"), "{err1}");

        let (code2, err2) = run_case("2", false);
        assert_eq!(code2, Some(101));
        assert!(
            err2.contains("index out of bounds at vec.dm:19: index 5 is outside 0...3"),
            "{err2}"
        );

        let (code3, err3) = run_case("3", true);
        assert_eq!(code3, Some(101));
        assert!(
            err3.contains("contract violation (requires) at bank.dm:12: amount > 0"),
            "{err3}"
        );
        assert!(err3.contains("stack backtrace:"), "{err3}");
    }
}
