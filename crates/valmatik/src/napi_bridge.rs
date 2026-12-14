//! ============================================================================
//! ValMatik v1.0.0 Community Edition - Created & Architected by Can Matik
//! Copyright (c) 2025-2026 Can Matik. Dual-licensed under Apache-2.0 OR MIT.
//! ============================================================================
//! `napi_bridge.rs` - Zero-Dependency Native In-Process Node.js Node-API (`N-API` v8)
//! Addon Entrypoint (`valmatik.node`).

use std::collections::HashMap;
use std::ffi::CStr;
use std::os::raw::{c_char, c_int, c_void};
use std::path::Path;
use std::sync::{Arc, Mutex, OnceLock};

use crate::ValMatikPipeline;

type NapiEnv = *mut c_void;
type NapiValue = *mut c_void;
type NapiCallbackInfo = *mut c_void;
type NapiCallback = unsafe extern "C" fn(NapiEnv, NapiCallbackInfo) -> NapiValue;

struct NapiHostTable {
    create_function: unsafe extern "C" fn(
        NapiEnv,
        *const c_char,
        usize,
        NapiCallback,
        *mut c_void,
        *mut NapiValue,
    ) -> c_int,
    set_named_property: unsafe extern "C" fn(NapiEnv, NapiValue, *const c_char, NapiValue) -> c_int,
    get_cb_info: unsafe extern "C" fn(
        NapiEnv,
        NapiCallbackInfo,
        *mut usize,
        *mut NapiValue,
        *mut NapiValue,
        *mut *mut c_void,
    ) -> c_int,
    get_value_string_utf8:
        unsafe extern "C" fn(NapiEnv, NapiValue, *mut c_char, usize, *mut usize) -> c_int,
    is_buffer: unsafe extern "C" fn(NapiEnv, NapiValue, *mut bool) -> c_int,
    get_buffer_info: unsafe extern "C" fn(NapiEnv, NapiValue, *mut *mut u8, *mut usize) -> c_int,
    create_string_utf8:
        unsafe extern "C" fn(NapiEnv, *const c_char, usize, *mut NapiValue) -> c_int,
    create_int32: unsafe extern "C" fn(NapiEnv, i32, *mut NapiValue) -> c_int,
    get_value_int32: unsafe extern "C" fn(NapiEnv, NapiValue, *mut i32) -> c_int,
    throw_error: unsafe extern "C" fn(NapiEnv, *const c_char, *const c_char) -> c_int,
}

unsafe impl Send for NapiHostTable {}
unsafe impl Sync for NapiHostTable {}

static NAPI_HOST: OnceLock<Option<NapiHostTable>> = OnceLock::new();
static PIPELINE_REGISTRY: OnceLock<Mutex<(i32, HashMap<i32, Arc<ValMatikPipeline>>)>> =
    OnceLock::new();

fn registry() -> &'static Mutex<(i32, HashMap<i32, Arc<ValMatikPipeline>>)> {
    PIPELINE_REGISTRY.get_or_init(|| Mutex::new((1, HashMap::new())))
}

#[cfg(unix)]
unsafe fn lookup_host_sym(name: &CStr) -> *mut c_void {
    unsafe extern "C" {
        fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
    }
    #[cfg(target_os = "macos")]
    let rtld_default = (-2isize) as *mut c_void;
    #[cfg(not(target_os = "macos"))]
    let rtld_default = std::ptr::null_mut();
    unsafe { dlsym(rtld_default, name.as_ptr()) }
}

#[cfg(windows)]
unsafe fn lookup_host_sym(name: &CStr) -> *mut c_void {
    unsafe extern "C" {
        fn GetModuleHandleA(lpModuleName: *const c_char) -> *mut c_void;
        fn GetProcAddress(hModule: *mut c_void, lpProcName: *const c_char) -> *mut c_void;
    }
    let h = unsafe { GetModuleHandleA(std::ptr::null()) };
    unsafe { GetProcAddress(h, name.as_ptr()) }
}

fn host() -> Option<&'static NapiHostTable> {
    NAPI_HOST
        .get_or_init(|| unsafe {
            let f1 = lookup_host_sym(c"napi_create_function");
            let f2 = lookup_host_sym(c"napi_set_named_property");
            let f3 = lookup_host_sym(c"napi_get_cb_info");
            let f4 = lookup_host_sym(c"napi_get_value_string_utf8");
            let f5 = lookup_host_sym(c"napi_is_buffer");
            let f6 = lookup_host_sym(c"napi_get_buffer_info");
            let f7 = lookup_host_sym(c"napi_create_string_utf8");
            let f9 = lookup_host_sym(c"napi_create_int32");
            let f10 = lookup_host_sym(c"napi_get_value_int32");
            let f11 = lookup_host_sym(c"napi_throw_error");
            if [f1, f2, f3, f4, f5, f6, f7, f9, f10, f11]
                .iter()
                .any(|p| p.is_null())
            {
                return None;
            }
            Some(NapiHostTable {
                create_function: std::mem::transmute(f1),
                set_named_property: std::mem::transmute(f2),
                get_cb_info: std::mem::transmute(f3),
                get_value_string_utf8: std::mem::transmute(f4),
                is_buffer: std::mem::transmute(f5),
                get_buffer_info: std::mem::transmute(f6),
                create_string_utf8: std::mem::transmute(f7),
                create_int32: std::mem::transmute(f9),
                get_value_int32: std::mem::transmute(f10),
                throw_error: std::mem::transmute(f11),
            })
        })
        .as_ref()
}

unsafe fn read_js_string(h: &NapiHostTable, env: NapiEnv, val: NapiValue) -> String {
    let mut len = 0usize;
    unsafe { (h.get_value_string_utf8)(env, val, std::ptr::null_mut(), 0, &mut len) };
    let mut buf = vec![0u8; len + 1];
    let mut written = 0usize;
    unsafe {
        (h.get_value_string_utf8)(
            env,
            val,
            buf.as_mut_ptr() as *mut c_char,
            buf.len(),
            &mut written,
        )
    };
    buf.truncate(written);
    String::from_utf8_lossy(&buf).into_owned()
}

unsafe fn read_js_bytes<'a>(
    h: &NapiHostTable,
    env: NapiEnv,
    val: NapiValue,
    scratch: &'a mut String,
) -> &'a [u8] {
    let mut is_buf = false;
    unsafe { (h.is_buffer)(env, val, &mut is_buf) };
    if is_buf {
        let mut ptr: *mut u8 = std::ptr::null_mut();
        let mut len = 0usize;
        unsafe { (h.get_buffer_info)(env, val, &mut ptr, &mut len) };
        if ptr.is_null() || len == 0 {
            &[]
        } else {
            unsafe { std::slice::from_raw_parts(ptr, len) }
        }
    } else {
        *scratch = unsafe { read_js_string(h, env, val) };
        scratch.as_bytes()
    }
}

unsafe fn make_js_string(h: &NapiHostTable, env: NapiEnv, s: &str) -> NapiValue {
    let mut out: NapiValue = std::ptr::null_mut();
    unsafe { (h.create_string_utf8)(env, s.as_ptr() as *const c_char, s.len(), &mut out) };
    out
}

unsafe extern "C" fn js_create_pipeline(env: NapiEnv, info: NapiCallbackInfo) -> NapiValue {
    let Some(h) = host() else {
        return std::ptr::null_mut();
    };
    let mut argc = 1usize;
    let mut argv = [std::ptr::null_mut(); 1];
    unsafe {
        (h.get_cb_info)(
            env,
            info,
            &mut argc,
            argv.as_mut_ptr(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    let label = if argc >= 1 {
        unsafe { read_js_string(h, env, argv[0]) }
    } else {
        format!("ValMatik v{}", crate::ENGINE_VERSION)
    };
    let mut guard = registry().lock().unwrap();
    let id = guard.0;
    guard.0 += 1;
    guard.1.insert(id, Arc::new(ValMatikPipeline::new(label)));
    let mut out: NapiValue = std::ptr::null_mut();
    unsafe { (h.create_int32)(env, id, &mut out) };
    out
}

unsafe extern "C" fn js_add_sch(env: NapiEnv, info: NapiCallbackInfo) -> NapiValue {
    let Some(h) = host() else {
        return std::ptr::null_mut();
    };
    let mut argc = 4usize;
    let mut argv = [std::ptr::null_mut(); 4];
    unsafe {
        (h.get_cb_info)(
            env,
            info,
            &mut argc,
            argv.as_mut_ptr(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    if argc < 4 {
        unsafe {
            (h.throw_error)(
                env,
                std::ptr::null(),
                c"addSch(handle, path, label, key) requires 4 args".as_ptr(),
            )
        };
        return std::ptr::null_mut();
    }
    let mut id = 0i32;
    unsafe { (h.get_value_int32)(env, argv[0], &mut id) };
    let path = unsafe { read_js_string(h, env, argv[1]) };
    let label = unsafe { read_js_string(h, env, argv[2]) };
    let key = unsafe { read_js_string(h, env, argv[3]) };

    let mut guard = registry().lock().unwrap();
    if let Some(pipe_arc) = guard.1.get_mut(&id) {
        let pipe = Arc::make_mut(pipe_arc);
        if let Err(e) = pipe.add_sch_file(Path::new(&path), label, key) {
            let msg = format!("ValMatik addSch error: {}\0", e);
            unsafe { (h.throw_error)(env, std::ptr::null(), msg.as_ptr() as *const c_char) };
        }
    }
    let mut out: NapiValue = std::ptr::null_mut();
    unsafe { (h.create_int32)(env, 0, &mut out) };
    out
}

unsafe extern "C" fn js_add_xsd(env: NapiEnv, info: NapiCallbackInfo) -> NapiValue {
    let Some(h) = host() else {
        return std::ptr::null_mut();
    };
    let mut argc = 3usize;
    let mut argv = [std::ptr::null_mut(); 3];
    unsafe {
        (h.get_cb_info)(
            env,
            info,
            &mut argc,
            argv.as_mut_ptr(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    if argc < 3 {
        unsafe {
            (h.throw_error)(
                env,
                std::ptr::null(),
                c"addXsd(handle, path, label) requires 3 args".as_ptr(),
            )
        };
        return std::ptr::null_mut();
    }
    let mut id = 0i32;
    unsafe { (h.get_value_int32)(env, argv[0], &mut id) };
    let path = unsafe { read_js_string(h, env, argv[1]) };
    let label = unsafe { read_js_string(h, env, argv[2]) };

    let mut guard = registry().lock().unwrap();
    if let Some(pipe_arc) = guard.1.get_mut(&id) {
        let pipe = Arc::make_mut(pipe_arc);
        if let Err(e) = pipe.add_xsd_file(Path::new(&path), label) {
            let msg = format!("ValMatik addXsd error: {}\0", e);
            unsafe { (h.throw_error)(env, std::ptr::null(), msg.as_ptr() as *const c_char) };
        }
    }
    let mut out: NapiValue = std::ptr::null_mut();
    unsafe { (h.create_int32)(env, 0, &mut out) };
    out
}

unsafe extern "C" fn js_validate_buffer(env: NapiEnv, info: NapiCallbackInfo) -> NapiValue {
    let Some(h) = host() else {
        return std::ptr::null_mut();
    };
    let mut argc = 2usize;
    let mut argv = [std::ptr::null_mut(); 2];
    unsafe {
        (h.get_cb_info)(
            env,
            info,
            &mut argc,
            argv.as_mut_ptr(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    if argc < 2 {
        unsafe {
            (h.throw_error)(
                env,
                std::ptr::null(),
                c"validate(handle, bufferOrString) requires 2 args".as_ptr(),
            )
        };
        return std::ptr::null_mut();
    }
    let mut id = 0i32;
    unsafe { (h.get_value_int32)(env, argv[0], &mut id) };
    let mut scratch = String::new();
    let doc_bytes = unsafe { read_js_bytes(h, env, argv[1], &mut scratch) };

    let pipe_clone = {
        let guard = registry().lock().unwrap();
        guard.1.get(&id).cloned()
    };
    let Some(pipe) = pipe_clone else {
        unsafe {
            (h.throw_error)(
                env,
                std::ptr::null(),
                c"Invalid ValMatik pipeline handle".as_ptr(),
            )
        };
        return std::ptr::null_mut();
    };

    let json = match pipe.validate_bytes(doc_bytes) {
        Ok(rep) => rep.to_valmatik_json(),
        Err(e) => format!(
            "{{\"isValid\":false,\"error\":\"{}\"}}",
            e.replace('"', "\\\"")
        ),
    };
    unsafe { make_js_string(h, env, &json) }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn napi_register_module_v1(env: NapiEnv, exports: NapiValue) -> NapiValue {
    let Some(h) = host() else { return exports };
    let fns: [(&CStr, NapiCallback); 4] = [
        (c"createPipeline", js_create_pipeline),
        (c"addSch", js_add_sch),
        (c"addXsd", js_add_xsd),
        (c"validateBuffer", js_validate_buffer),
    ];
    for (name, cb) in fns {
        let mut fn_val: NapiValue = std::ptr::null_mut();
        unsafe {
            (h.create_function)(
                env,
                name.as_ptr(),
                usize::MAX,
                cb,
                std::ptr::null_mut(),
                &mut fn_val,
            );
            (h.set_named_property)(env, exports, name.as_ptr(), fn_val);
        }
    }
    let author_str = unsafe { make_js_string(h, env, "Can Matik") };
    let ver_str = unsafe { make_js_string(h, env, crate::ENGINE_VERSION) };
    unsafe {
        (h.set_named_property)(env, exports, c"author".as_ptr(), author_str);
        (h.set_named_property)(env, exports, c"version".as_ptr(), ver_str);
    }
    exports
}
