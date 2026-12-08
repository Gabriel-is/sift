//! OpenGL function lookup for mpv render contexts.
//!
//! mpv resolves the GL functions it needs while a render context is being
//! created. eframe only lends us a lookup function during startup, but the
//! preview pane's player is made later. (Adapted from scrub.)
//!
//! So the first context (created at startup) goes through `recording_cb`,
//! which forwards to eframe and remembers every name and pointer. Later
//! contexts use `cached_cb`, which answers from that record. The same mpv
//! asks for the same functions, and with a single GL context the pointers
//! stay valid. Anything not recorded falls back to the platform loader.

use std::collections::HashMap;
use std::ffi::{c_char, c_void, CStr};
use std::sync::{Mutex, OnceLock};

/// The borrowed lookup eframe provides during startup.
pub type BorrowedGetProc<'a> = &'a dyn Fn(&CStr) -> *const c_void;

fn cache() -> &'static Mutex<HashMap<String, usize>> {
    static CACHE: OnceLock<Mutex<HashMap<String, usize>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// # Safety
/// `ctx` must point to a live `BorrowedGetProc` for the duration of the call.
pub unsafe extern "C" fn recording_cb(ctx: *mut c_void, name: *const c_char) -> *mut c_void {
    let f = &*(ctx as *const BorrowedGetProc);
    let n = CStr::from_ptr(name);
    let p = f(n) as *mut c_void;
    if !p.is_null() {
        cache().lock().unwrap().insert(n.to_string_lossy().into_owned(), p as usize);
    }
    p
}

/// # Safety
/// Must be called on the GL thread with the app's context current.
pub unsafe extern "C" fn cached_cb(_ctx: *mut c_void, name: *const c_char) -> *mut c_void {
    let n = CStr::from_ptr(name);
    if let Some(&p) = cache().lock().unwrap().get(n.to_string_lossy().as_ref()) {
        return p as *mut c_void;
    }
    platform_proc(n)
}

#[cfg(windows)]
fn platform_proc(name: &CStr) -> *mut c_void {
    static LIB: OnceLock<Option<libloading::Library>> = OnceLock::new();
    let Some(lib) = LIB.get_or_init(|| unsafe { libloading::Library::new("opengl32.dll").ok() }) else {
        return std::ptr::null_mut();
    };
    unsafe {
        type Wgl = unsafe extern "system" fn(*const c_char) -> *mut c_void;
        if let Ok(wgl) = lib.get::<Wgl>(b"wglGetProcAddress\0") {
            let p = wgl(name.as_ptr());
            // wglGetProcAddress signals failure with 0, 1, 2, 3 or -1.
            if !matches!(p as isize, -1..=3) {
                return p;
            }
        }
        // Core GL 1.1 functions come straight from opengl32.dll.
        lib.get::<*mut c_void>(name.to_bytes_with_nul()).map(|s| *s).unwrap_or(std::ptr::null_mut())
    }
}

/// macOS: every GL entry point is an exported symbol of OpenGL.framework.
#[cfg(target_os = "macos")]
fn platform_proc(name: &CStr) -> *mut c_void {
    static LIB: OnceLock<Option<libloading::Library>> = OnceLock::new();
    let Some(lib) = LIB.get_or_init(|| unsafe {
        libloading::Library::new("/System/Library/Frameworks/OpenGL.framework/OpenGL").ok()
    }) else {
        return std::ptr::null_mut();
    };
    unsafe { lib.get::<*mut c_void>(name.to_bytes_with_nul()).map(|s| *s).unwrap_or(std::ptr::null_mut()) }
}

/// Linux: GLX first (X11), then EGL (Wayland).
#[cfg(not(any(windows, target_os = "macos")))]
fn platform_proc(name: &CStr) -> *mut c_void {
    type Gpa = unsafe extern "C" fn(*const c_char) -> *mut c_void;
    static LIBS: OnceLock<Vec<(libloading::Library, &'static [u8])>> = OnceLock::new();
    let libs = LIBS.get_or_init(|| {
        [("libGL.so.1", &b"glXGetProcAddressARB\0"[..]), ("libEGL.so.1", &b"eglGetProcAddress\0"[..])]
            .into_iter()
            .filter_map(|(n, f)| unsafe { libloading::Library::new(n).ok() }.map(|l| (l, f)))
            .collect()
    });
    for (lib, f) in libs {
        unsafe {
            if let Ok(gpa) = lib.get::<Gpa>(f) {
                let p = gpa(name.as_ptr());
                if !p.is_null() {
                    return p;
                }
            }
        }
    }
    std::ptr::null_mut()
}
