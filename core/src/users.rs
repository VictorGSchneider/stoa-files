//! User and group names through NSS (getpwuid_r/getgrgid_r), so systemd-homed
//! and LDAP users have names too. Each id is looked up once.
use std::collections::HashMap;
use std::ffi::CStr;
use std::sync::{Mutex, OnceLock};

fn cached(
    table: &'static OnceLock<Mutex<HashMap<u32, Option<&'static str>>>>,
    id: u32,
    look: fn(u32) -> Option<String>,
) -> Option<&'static str> {
    let mut t = table.get_or_init(Default::default).lock().expect("names");
    *t.entry(id)
        .or_insert_with(|| look(id).map(|s| &*Box::leak(s.into_boxed_str())))
}

fn passwd(uid: u32) -> Option<String> {
    let mut buf = vec![0 as libc::c_char; 4096];
    let mut pw: libc::passwd = unsafe { std::mem::zeroed() };
    let mut out = std::ptr::null_mut();
    // SAFETY: buffers are valid for the call; the result points into `buf`.
    let rc = unsafe { libc::getpwuid_r(uid, &mut pw, buf.as_mut_ptr(), buf.len(), &mut out) };
    (rc == 0 && !out.is_null()).then(|| {
        unsafe { CStr::from_ptr(pw.pw_name) }
            .to_string_lossy()
            .into_owned()
    })
}

fn group(gid: u32) -> Option<String> {
    let mut buf = vec![0 as libc::c_char; 4096];
    let mut gr: libc::group = unsafe { std::mem::zeroed() };
    let mut out = std::ptr::null_mut();
    // SAFETY: as above.
    let rc = unsafe { libc::getgrgid_r(gid, &mut gr, buf.as_mut_ptr(), buf.len(), &mut out) };
    (rc == 0 && !out.is_null()).then(|| {
        unsafe { CStr::from_ptr(gr.gr_name) }
            .to_string_lossy()
            .into_owned()
    })
}

/// Interned name, for sorting without allocating.
pub fn user_key(uid: u32) -> Option<&'static str> {
    static T: OnceLock<Mutex<HashMap<u32, Option<&'static str>>>> = OnceLock::new();
    cached(&T, uid, passwd)
}

pub fn group_key(gid: u32) -> Option<&'static str> {
    static T: OnceLock<Mutex<HashMap<u32, Option<&'static str>>>> = OnceLock::new();
    cached(&T, gid, group)
}

/// The name, or the number when no one knows it.
pub fn user_name(uid: u32) -> String {
    user_key(uid).map_or_else(|| uid.to_string(), str::to_owned)
}
pub fn group_name(gid: u32) -> String {
    group_key(gid).map_or_else(|| gid.to_string(), str::to_owned)
}
