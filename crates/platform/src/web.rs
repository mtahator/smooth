//! Fetching documents, and new versions of the program.
use std::ffi::c_void;
use windows::core::*;
use windows::Win32::Foundation::E_INVALIDARG;
use windows::Win32::Networking::WinHttp::*;

struct Handle(*mut c_void);
impl Handle {
    fn new(p: *mut c_void) -> Result<Handle> {
        if p.is_null() {
            Err(Error::from_thread())
        } else {
            Ok(Handle(p))
        }
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = WinHttpCloseHandle(self.0);
        }
    }
}

const LIMIT: usize = 8 << 20;

pub fn get(url: &str) -> Result<String> {
    fetch(url, LIMIT, |_| {}).map(|b| String::from_utf8_lossy(&b).into_owned())
}
/// The server has answered that there is no such thing.
pub fn missing(e: &Error) -> bool {
    e.code() == status(404)
}
fn status(code: u32) -> HRESULT {
    HRESULT(0x8019_0000u32 as i32 | code as i32)
}

/// A question with a key in it: `headers` are lines separated by `\r\n`, and with a `body` it is a POST.
/// Plain HTTP is allowed to this computer only, and nobody is followed elsewhere with the key.
pub fn ask(url: &str, headers: &str, body: Option<&str>) -> Result<String> {
    request(url, headers, body, true, LIMIT, 10_000, |_| {}).map(|b| String::from_utf8_lossy(&b).into_owned())
}
/// The same with `wait` milliseconds for each step of the way.
pub fn ask_within(url: &str, headers: &str, body: &str, wait: i32) -> Result<String> {
    request(url, headers, Some(body), true, LIMIT, wait, |_| {}).map(|b| String::from_utf8_lossy(&b).into_owned())
}
/// The same for an answer that takes minutes to be written.
pub fn ask_slowly(url: &str, headers: &str, body: &str) -> Result<String> {
    request(url, headers, Some(body), true, LIMIT, 600_000, |_| {}).map(|b| String::from_utf8_lossy(&b).into_owned())
}

/// The words of a refusal, after a colon: most services put them in `error.message` or `message`.
fn refusal(reply: &str) -> String {
    let at = reply.find("\"message\"").map(|i| &reply[i + 9..]);
    let words = at.and_then(|r| r.trim_start().strip_prefix(':')).and_then(|r| r.trim_start().strip_prefix('"'));
    let words: String = words.map(|w| w.split('"').next().unwrap_or("").chars().take(200).collect()).unwrap_or_default();
    if words.is_empty() { words } else { format!(": {words}") }
}

/// Not more than about `limit` bytes. `so_far` hears how many there are.
pub fn fetch(url: &str, limit: usize, so_far: impl FnMut(usize)) -> Result<Vec<u8>> {
    request(url, "", None, false, limit, 10_000, so_far)
}

fn request(url: &str, headers: &str, body: Option<&str>, private: bool, limit: usize, wait: i32, mut so_far: impl FnMut(usize)) -> Result<Vec<u8>> {
    unsafe {
        let wide: Vec<u16> = url.encode_utf16().collect();
        let mut u = URL_COMPONENTS { dwStructSize: size_of::<URL_COMPONENTS>() as u32, dwHostNameLength: u32::MAX, dwUrlPathLength: u32::MAX, ..Default::default() };
        WinHttpCrackUrl(&wide, 0, &mut u)?;
        // Nothing has a reason to travel unencrypted, unless it never leaves this computer.
        let secure = u.nScheme == WINHTTP_INTERNET_SCHEME_HTTPS;
        let local = private && (url.starts_with("http://127.0.0.1:") || url.starts_with("https://127.0.0.1:"));
        if !secure && !local {
            return Err(E_INVALIDARG.into());
        }
        let host = HSTRING::from_wide(std::slice::from_raw_parts(u.lpszHostName.0, u.dwHostNameLength as usize));
        let path = HSTRING::from_wide(std::slice::from_raw_parts(u.lpszUrlPath.0, wide.as_ptr_range().end.offset_from(u.lpszUrlPath.0) as usize));
        let agent = HSTRING::from(concat!("Smooth/", env!("CARGO_PKG_VERSION")));
        let s = Handle::new(WinHttpOpen(&agent, if local { WINHTTP_ACCESS_TYPE_NO_PROXY } else { WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY }, None, None, 0))?;
        WinHttpSetTimeouts(s.0, 5000, 5000, 30000, wait)?;
        if wait > 10_000 {
            WinHttpSetOption(Some(s.0), WINHTTP_OPTION_RECEIVE_RESPONSE_TIMEOUT, Some(&(wait as u32).to_ne_bytes()))?;
        }
        // No compression: with it, reading fails on some machines, and the documents are small.
        let c = Handle::new(WinHttpConnect(s.0, &host, u.nPort, 0))?;
        let verb = if body.is_some() { w!("POST") } else { w!("GET") };
        let flags = if secure { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) };
        let r = Handle::new(WinHttpOpenRequest(c.0, verb, &path, None, None, std::ptr::null(), flags))?;
        if private {
            WinHttpSetOption(Some(r.0), WINHTTP_OPTION_REDIRECT_POLICY, Some(&WINHTTP_OPTION_REDIRECT_POLICY_NEVER.to_ne_bytes()))?;
        }
        if local && secure {
            // A server on this computer signs its own certificate; nothing else is let off.
            let lax = SECURITY_FLAG_IGNORE_UNKNOWN_CA | SECURITY_FLAG_IGNORE_CERT_CN_INVALID | SECURITY_FLAG_IGNORE_CERT_DATE_INVALID;
            WinHttpSetOption(Some(r.0), WINHTTP_OPTION_SECURITY_FLAGS, Some(&lax.to_ne_bytes()))?;
        }
        if !headers.is_empty() {
            let lines: Vec<u16> = headers.encode_utf16().collect();
            WinHttpAddRequestHeaders(r.0, &lines, WINHTTP_ADDREQ_FLAG_ADD)?;
        }
        match body {
            Some(b) => WinHttpSendRequest(r.0, None, Some(b.as_ptr() as _), b.len() as u32, b.len() as u32, 0)?,
            None => WinHttpSendRequest(r.0, None, None, 0, 0, 0)?,
        }
        WinHttpReceiveResponse(r.0, std::ptr::null_mut())?;
        let (mut code, mut n) = (0u32, 4u32);
        WinHttpQueryHeaders(r.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, None, Some(&mut code as *mut _ as _), &mut n, std::ptr::null_mut())?;
        if code != 200 {
            // A service says in the reply why it refused.
            let mut why = vec![];
            let mut b = [0u8; 2048];
            while private && why.len() < 8192 {
                let mut n = 0;
                if WinHttpReadData(r.0, b.as_mut_ptr() as _, b.len() as u32, &mut n).is_err() || n == 0 {
                    break;
                }
                why.extend_from_slice(&b[..n as usize]);
            }
            let why = refusal(&String::from_utf8_lossy(&why));
            return Err(Error::new(status(code), format!("HTTP {code}{why}")));
        }
        let mut out = vec![];
        let mut b = [0u8; 16384];
        loop {
            let mut n = 0;
            WinHttpReadData(r.0, b.as_mut_ptr() as _, b.len() as u32, &mut n)?;
            if n == 0 || out.len() > limit {
                break;
            }
            out.extend_from_slice(&b[..n as usize]);
            so_far(out.len());
        }
        Ok(out)
    }
}
