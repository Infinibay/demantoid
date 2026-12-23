//! Wall-clock time, monotonic clock, high-resolution sleep, and portable timezone queries.

use core::ffi::{c_char, c_int};
use std::sync::OnceLock;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::os::errnos;
use crate::string::{dm_string_from_bytes, dm_string_from_static, DmString};

static MONO_EPOCH: OnceLock<Instant> = OnceLock::new();

#[no_mangle]
pub extern "C" fn dm_rt_time_now_ms() -> i64 {
    match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(d) => (d.as_secs() as i64)
            .saturating_mul(1000)
            .saturating_add(d.subsec_millis() as i64),
        Err(e) => {
            let d = e.duration();
            -((d.as_secs() as i64)
                .saturating_mul(1000)
                .saturating_add(d.subsec_millis() as i64))
        }
    }
}

#[no_mangle]
pub extern "C" fn dm_rt_time_monotonic_ns() -> i64 {
    let origin = *MONO_EPOCH.get_or_init(Instant::now);
    // Add 1_000_000 ns base so the monotonic clock is strictly positive even on the first call.
    let elapsed = Instant::now().saturating_duration_since(origin);
    (elapsed.as_nanos().min((i64::MAX - 1_000_000) as u128) as i64) + 1_000_000
}

#[no_mangle]
pub extern "C" fn dm_rt_sleep_ns(ns: i64) {
    if ns <= 0 {
        return;
    }
    std::thread::sleep(Duration::from_nanos(ns as u64));
}

// ==================== Portable Timezone Queries ====================

#[repr(C)]
struct CTm {
    tm_sec: c_int,
    tm_min: c_int,
    tm_hour: c_int,
    tm_mday: c_int,
    tm_mon: c_int,
    tm_year: c_int,
    tm_wday: c_int,
    tm_yday: c_int,
    tm_isdst: c_int,
    // Generous trailing storage for platform extensions (tm_gmtoff, tm_zone on glibc/BSD/macOS)
    _ext: [usize; 4],
}

#[cfg(all(
    unix,
    any(
        target_pointer_width = "64",
        target_env = "musl",
        target_os = "netbsd",
        target_os = "openbsd",
        target_arch = "riscv32"
    )
))]
type UnixTimeT = i64;

#[cfg(all(
    unix,
    not(any(
        target_pointer_width = "64",
        target_env = "musl",
        target_os = "netbsd",
        target_os = "openbsd",
        target_arch = "riscv32"
    ))
))]
type UnixTimeT = core::ffi::c_long;

#[cfg(unix)]
extern "C" {
    fn localtime_r(timep: *const UnixTimeT, result: *mut CTm) -> *mut CTm;
    fn gmtime_r(timep: *const UnixTimeT, result: *mut CTm) -> *mut CTm;
    fn strftime(s: *mut c_char, max: usize, format: *const c_char, tm: *const CTm) -> usize;
}

#[cfg(windows)]
extern "C" {
    fn _localtime64_s(tm: *mut CTm, timep: *const i64) -> c_int;
    fn _gmtime64_s(tm: *mut CTm, timep: *const i64) -> c_int;
    fn strftime(s: *mut c_char, max: usize, format: *const c_char, tm: *const CTm) -> usize;
}

#[cfg(unix)]
unsafe fn get_local_and_utc_tm(unix_secs: i64) -> Option<(CTm, CTm)> {
    let _env_guard = crate::os::env_read_lock();
    let t = UnixTimeT::try_from(unix_secs).ok()?;
    let mut local_tm: CTm = core::mem::zeroed();
    let mut utc_tm: CTm = core::mem::zeroed();
    if localtime_r(&t, &mut local_tm).is_null() || gmtime_r(&t, &mut utc_tm).is_null() {
        return None;
    }
    Some((local_tm, utc_tm))
}

#[cfg(windows)]
unsafe fn get_local_and_utc_tm(unix_secs: i64) -> Option<(CTm, CTm)> {
    let _env_guard = crate::os::env_read_lock();
    let t = unix_secs;
    let mut local_tm: CTm = core::mem::zeroed();
    let mut utc_tm: CTm = core::mem::zeroed();
    if _localtime64_s(&mut local_tm, &t) != 0 || _gmtime64_s(&mut utc_tm, &t) != 0 {
        return None;
    }
    Some((local_tm, utc_tm))
}

#[cfg(not(any(unix, windows)))]
unsafe fn get_local_and_utc_tm(_unix_secs: i64) -> Option<(CTm, CTm)> {
    None
}

#[no_mangle]
pub extern "C" fn dm_os_tz_offset_secs(unix_secs: i64) -> i32 {
    let Some((local_tm, utc_tm)) = (unsafe { get_local_and_utc_tm(unix_secs) }) else {
        return 0;
    };
    let mut day_diff = (local_tm.tm_yday as i64) - (utc_tm.tm_yday as i64);
    if local_tm.tm_year > utc_tm.tm_year {
        day_diff = 1;
    } else if local_tm.tm_year < utc_tm.tm_year {
        day_diff = -1;
    }
    let l_sec =
        (local_tm.tm_hour as i64) * 3600 + (local_tm.tm_min as i64) * 60 + (local_tm.tm_sec as i64);
    let u_sec =
        (utc_tm.tm_hour as i64) * 3600 + (utc_tm.tm_min as i64) * 60 + (utc_tm.tm_sec as i64);
    (day_diff * 86400 + (l_sec - u_sec)) as i32
}

#[no_mangle]
pub unsafe extern "C" fn dm_os_tz_name(out: *mut DmString, unix_secs: i64) -> i32 {
    if out.is_null() {
        return -errnos::EINVAL;
    }
    let Some((local_tm, _)) = get_local_and_utc_tm(unix_secs) else {
        *out = dm_string_from_static(c"UTC".as_ptr(), 3);
        return 0;
    };
    #[cfg(any(unix, windows))]
    {
        let mut buf = [0u8; 128];
        let n = strftime(
            buf.as_mut_ptr() as *mut c_char,
            buf.len(),
            c"%Z".as_ptr(),
            &local_tm,
        );
        if n == 0 {
            *out = dm_string_from_static(c"UTC".as_ptr(), 3);
        } else {
            *out = dm_string_from_bytes(buf.as_ptr() as *const c_char, n);
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = local_tm;
        *out = dm_string_from_static(c"UTC".as_ptr(), 3);
    }
    0
}
