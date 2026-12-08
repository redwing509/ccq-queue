//! The few libc calls the runner needs (std has no wrappers): signals, process groups, local
//! time with zone name, statvfs, nice.

use std::ffi::CStr;
use std::os::raw::{c_char, c_int, c_long, c_ulong};
use std::sync::atomic::{AtomicBool, Ordering};

pub const SIGTERM: c_int = 15;
pub const SIGKILL: c_int = 9;
pub const SIGSTOP: c_int = 19;
pub const SIGCONT: c_int = 18;

#[repr(C)]
struct Tm {
    tm_sec: c_int,
    tm_min: c_int,
    tm_hour: c_int,
    tm_mday: c_int,
    tm_mon: c_int,
    tm_year: c_int,
    tm_wday: c_int,
    tm_yday: c_int,
    tm_isdst: c_int,
    tm_gmtoff: c_long,
    tm_zone: *const c_char,
}

#[repr(C)]
struct StatVfs {
    f_bsize: c_ulong,
    f_frsize: c_ulong,
    f_blocks: c_ulong,
    f_bfree: c_ulong,
    f_bavail: c_ulong,
    f_files: c_ulong,
    f_ffree: c_ulong,
    f_favail: c_ulong,
    f_fsid: c_ulong,
    f_flag: c_ulong,
    f_namemax: c_ulong,
    spare: [c_int; 6],
}

extern "C" {
    fn signal(signum: c_int, handler: extern "C" fn(c_int)) -> usize;
    fn killpg(pgrp: c_int, sig: c_int) -> c_int;
    fn kill(pid: c_int, sig: c_int) -> c_int;
    pub fn setsid() -> c_int;
    fn nice(inc: c_int) -> c_int;
    fn time(t: *mut i64) -> i64;
    fn localtime_r(t: *const i64, out: *mut Tm) -> *mut Tm;
    fn strftime(s: *mut c_char, max: usize, fmt: *const c_char, tm: *const Tm) -> usize;
    fn statvfs(path: *const c_char, buf: *mut StatVfs) -> c_int;
}

static STOP: AtomicBool = AtomicBool::new(false);

extern "C" fn on_term(_: c_int) {
    STOP.store(true, Ordering::SeqCst);
}

pub fn install_sigterm() {
    unsafe {
        signal(SIGTERM, on_term);
    }
}

pub fn stop_requested() -> bool {
    STOP.load(Ordering::SeqCst)
}

/// `os.killpg`; false when the group no longer exists.
pub fn killpg_sig(pgid: u32, sig: c_int) -> bool {
    unsafe { killpg(pgid as c_int, sig) == 0 }
}

pub fn kill_sig(pid: i32, sig: c_int) -> bool {
    unsafe { kill(pid, sig) == 0 }
}

/// `os.nice(0)`: the current niceness.
pub fn current_nice() -> i32 {
    unsafe { nice(0) }
}

/// `time.strftime(fmt)` in local time.
pub fn strftime_now(fmt: &str) -> String {
    let c_fmt = match std::ffi::CString::new(fmt) {
        Ok(c) => c,
        Err(_) => return String::new(),
    };
    unsafe {
        let mut t: i64 = 0;
        time(&mut t);
        let mut tm: Tm = std::mem::zeroed();
        if localtime_r(&t, &mut tm).is_null() {
            return String::new();
        }
        let mut buf = [0 as c_char; 128];
        let n = strftime(buf.as_mut_ptr(), buf.len(), c_fmt.as_ptr(), &tm);
        CStr::from_ptr(buf.as_ptr()).to_string_lossy()[..n.min(127)].to_string()
    }
}

/// Unprivileged free space of the filesystem holding `path`, in GiB.
pub fn free_gb(path: &str) -> f64 {
    let c = match std::ffi::CString::new(path) {
        Ok(c) => c,
        Err(_) => return 0.0,
    };
    unsafe {
        let mut st: StatVfs = std::mem::zeroed();
        if statvfs(c.as_ptr(), &mut st) != 0 {
            return 0.0;
        }
        st.f_bavail as f64 * st.f_frsize as f64 / (1024.0 * 1024.0 * 1024.0)
    }
}
