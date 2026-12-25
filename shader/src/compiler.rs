//! The shader compiler that comes with Windows.

use std::ffi::{CStr, c_char, c_void};
use std::ptr::{null, null_mut};
use std::slice;

windows_link::link!("d3dcompiler_47.dll" "system" fn D3DCompile(
    source: *const c_void, length: usize, name: *const c_char, defines: *const c_void,
    include: *const c_void, function: *const c_char, profile: *const c_char, flags: u32,
    effect_flags: u32, code: *mut *mut Blob, messages: *mut *mut Blob
) -> i32);

const ENABLE_STRICTNESS: u32 = 1 << 11;
const OPTIMIZATION_LEVEL3: u32 = 1 << 15;

/// `ID3DBlob`
#[repr(C)]
struct Blob {
    functions: *const Functions,
}

#[repr(C)]
struct Functions {
    query_interface: usize,
    add_ref: usize,
    release: unsafe extern "system" fn(*mut Blob) -> u32,
    pointer: unsafe extern "system" fn(*mut Blob) -> *const u8,
    size: unsafe extern "system" fn(*mut Blob) -> usize,
}

/// Returns the program of one function, and warnings. The error is what the compiler says.
pub(crate) fn run(
    source: &str,
    function: &CStr,
    profile: &CStr,
) -> Result<(Vec<u8>, String), String> {
    let (mut code, mut messages) = (null_mut(), null_mut());
    // SAFETY: everything the pointers lead to outlives the call. The strings end with a zero, and
    // `source` comes with its length. The compiler writes null or a blob that is ours to release.
    let (status, code, messages) = unsafe {
        let status = D3DCompile(
            source.as_ptr().cast(),
            source.len(),
            null(),
            null(),
            null(),
            function.as_ptr(),
            profile.as_ptr(),
            ENABLE_STRICTNESS | OPTIMIZATION_LEVEL3,
            0,
            &mut code,
            &mut messages,
        );
        (status, take(code), take(messages))
    };
    let messages = String::from_utf8_lossy(&messages);
    let messages = messages.trim_end_matches(['\0', '\n']).to_string();
    if status >= 0 && !code.is_empty() {
        Ok((code, messages))
    } else if messages.is_empty() {
        Err(format!("the shader compiler failed: {status:#010x}"))
    } else {
        Err(messages)
    }
}

/// Copies a blob and releases it. No blob is empty.
///
/// # Safety
///
/// `blob` is null or a blob that nothing else uses afterwards.
unsafe fn take(blob: *mut Blob) -> Vec<u8> {
    if blob.is_null() {
        return Vec::new();
    }
    // SAFETY: the caller gives a blob that is alive, and its bytes live as long as it does.
    unsafe {
        let functions = &*(*blob).functions;
        let bytes = slice::from_raw_parts((functions.pointer)(blob), (functions.size)(blob));
        let bytes = bytes.to_vec();
        (functions.release)(blob);
        bytes
    }
}
