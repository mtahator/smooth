//! One secret of the user's, kept by Windows in the Credential Manager rather than in a file.
use windows::core::*;
use windows::Win32::Security::Credentials::*;

pub fn write(name: &str, value: &str) -> bool {
    let name = HSTRING::from(name);
    let c = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: PWSTR(name.as_ptr() as *mut _),
        CredentialBlob: value.as_ptr() as *mut _,
        CredentialBlobSize: value.len() as u32,
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        ..Default::default()
    };
    unsafe { CredWriteW(&c, 0) }.is_ok()
}

pub fn read(name: &str) -> Option<String> {
    let name = HSTRING::from(name);
    unsafe {
        let mut p = std::ptr::null_mut();
        CredReadW(&name, CRED_TYPE_GENERIC, None, &mut p).ok()?;
        let c = &*p;
        let bytes = if c.CredentialBlob.is_null() { &[][..] } else { std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize) };
        let value = String::from_utf8(bytes.to_vec()).ok().filter(|v| !v.is_empty());
        CredFree(p as *const _);
        value
    }
}

pub fn delete(name: &str) -> bool {
    unsafe { CredDeleteW(&HSTRING::from(name), CRED_TYPE_GENERIC, None) }.is_ok()
}
