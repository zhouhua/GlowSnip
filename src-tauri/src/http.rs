use crate::session::Result;
use std::sync::atomic::{AtomicBool, Ordering};

const MAX_BODY: usize = 2_000_000;

pub fn get(url: &str, headers: &[(&str, &str)]) -> Result<String> {
    let packed = headers
        .iter()
        .map(|(name, value)| format!("{name}: {value}"))
        .collect::<Vec<_>>()
        .join("\n");
    let cancel = AtomicBool::new(false);
    let bytes = get_bytes(url, &packed, &cancel)?;
    if bytes.len() > MAX_BODY {
        return Err("update");
    }
    String::from_utf8(bytes).map_err(|_| "update")
}

pub fn post_stream(
    url: &str,
    headers: &[(&str, &str)],
    body: &str,
    cancel: &AtomicBool,
    on_chunk: &mut dyn FnMut(&[u8]) -> Result<()>,
) -> Result<String> {
    let packed = headers
        .iter()
        .map(|(name, value)| format!("{name}: {value}"))
        .collect::<Vec<_>>()
        .join("\n");
    let bytes = post_bytes(url, &packed, body, cancel, on_chunk)?;
    if bytes.len() > MAX_BODY {
        return Err("ai");
    }
    String::from_utf8(bytes).map_err(|_| "ai")
}

#[cfg(target_os = "macos")]
fn post_bytes(
    url: &str,
    headers: &str,
    body: &str,
    cancel: &AtomicBool,
    on_chunk: &mut dyn FnMut(&[u8]) -> Result<()>,
) -> Result<Vec<u8>> {
    use std::ffi::{c_char, c_void, CString};
    extern "C" {
        fn gs_http_stream(
            url: *const c_char,
            headers: *const c_char,
            body: *const c_char,
            chunk: Option<extern "C" fn(*mut c_void, *const u8, usize)>,
            cancel: Option<extern "C" fn(*mut c_void) -> i32>,
            ctx: *mut c_void,
            out: *mut *mut c_char,
            out_len: *mut usize,
        ) -> i32;
        fn free(ptr: *mut c_void);
    }
    struct Ctx {
        cancel: *const AtomicBool,
        tx: std::sync::mpsc::Sender<Vec<u8>>,
    }
    extern "C" fn chunk(ctx: *mut c_void, bytes: *const u8, len: usize) {
        let ctx = unsafe { &*(ctx as *mut Ctx) };
        if bytes.is_null() || len == 0 {
            return;
        }
        let slice = unsafe { std::slice::from_raw_parts(bytes, len) };
        let _ = ctx.tx.send(slice.to_vec());
    }
    extern "C" fn stopped(ctx: *mut c_void) -> i32 {
        let ctx = unsafe { &*(ctx as *mut Ctx) };
        i32::from(unsafe { &*ctx.cancel }.load(Ordering::SeqCst))
    }
    let url = CString::new(url).map_err(|_| "aiUrl")?;
    let headers = CString::new(headers).map_err(|_| "ai")?;
    let body = CString::new(body).map_err(|_| "ai")?;
    let (tx, rx) = std::sync::mpsc::channel();
    let ctx = Box::new(Ctx {
        cancel: cancel as *const AtomicBool,
        tx,
    });
    let ctx_ptr = Box::into_raw(ctx) as usize;
    let worker = std::thread::spawn(move || {
        let ctx_ptr = ctx_ptr as *mut Ctx;
        let mut raw = std::ptr::null_mut();
        let mut len = 0usize;
        let ok = unsafe {
            gs_http_stream(
                url.as_ptr(),
                headers.as_ptr(),
                body.as_ptr(),
                Some(chunk),
                Some(stopped),
                ctx_ptr.cast(),
                &mut raw,
                &mut len,
            )
        };
        let bytes = if ok == 0 && !raw.is_null() {
            let bytes = unsafe { std::slice::from_raw_parts(raw.cast::<u8>(), len) }.to_vec();
            unsafe { free(raw.cast()) };
            Some(bytes)
        } else {
            if !raw.is_null() {
                unsafe { free(raw.cast()) };
            }
            None
        };
        unsafe {
            drop(Box::from_raw(ctx_ptr));
        }
        bytes
    });
    let mut failed = false;
    loop {
        match rx.recv_timeout(std::time::Duration::from_millis(50)) {
            Ok(chunk) => {
                if on_chunk(&chunk).is_err() {
                    cancel.store(true, Ordering::SeqCst);
                    failed = true;
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                if worker.is_finished() {
                    while let Ok(chunk) = rx.try_recv() {
                        if on_chunk(&chunk).is_err() {
                            failed = true;
                        }
                    }
                    break;
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    let bytes = worker.join().map_err(|_| "ai")?;
    if cancel.load(Ordering::SeqCst) {
        return Err("stopped");
    }
    if failed {
        return Err("ai");
    }
    bytes.ok_or("ai")
}

#[cfg(windows)]
fn post_bytes(
    url: &str,
    headers: &str,
    body: &str,
    cancel: &AtomicBool,
    on_chunk: &mut dyn FnMut(&[u8]) -> Result<()>,
) -> Result<Vec<u8>> {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Networking::WinHttp::*;
    let secure = url.starts_with("https://");
    let rest = url.split_once("://").ok_or("aiUrl")?.1;
    let host_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let hostport = &rest[..host_end];
    let path = match rest[host_end..].chars().next() {
        Some('/') => rest[host_end..].to_string(),
        Some(_) => format!("/{}", &rest[host_end..]),
        None => "/".to_string(),
    };
    let (host, port) = if let Some(inner) = hostport.strip_prefix('[') {
        let (host, tail) = inner.split_once(']').ok_or("aiUrl")?;
        let port = tail
            .strip_prefix(':')
            .and_then(|value| value.parse().ok())
            .unwrap_or(if secure { 443 } else { 80 });
        (host.to_string(), port)
    } else if let Some((host, port)) = hostport.rsplit_once(':') {
        (host.to_string(), port.parse().map_err(|_| "aiUrl")?)
    } else {
        (hostport.to_string(), if secure { 443 } else { 80 })
    };
    let wide = |text: &str| {
        text.encode_utf16()
            .chain(std::iter::once(0))
            .collect::<Vec<u16>>()
    };
    let agent = wide("GlowSnip");
    let host_w = wide(&host);
    let path_w = wide(&path);
    let verb = wide("POST");
    let mut header_text = String::from("Content-Type: application/json\r\n");
    if !headers.is_empty() {
        header_text.push_str(&headers.replace('\n', "\r\n"));
        header_text.push_str("\r\n");
    }
    let headers_w = wide(&header_text);
    unsafe {
        let session = WinHttpOpen(
            agent.as_ptr(),
            WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
            null(),
            null(),
            0,
        );
        if session.is_null() {
            return Err("ai");
        }
        let _ = WinHttpSetTimeouts(session, 15000, 15000, 60000, 60000);
        let connect = WinHttpConnect(session, host_w.as_ptr(), port, 0);
        if connect.is_null() {
            WinHttpCloseHandle(session);
            return Err("ai");
        }
        let flags = if secure { WINHTTP_FLAG_SECURE } else { 0 };
        let request = WinHttpOpenRequest(
            connect,
            verb.as_ptr(),
            path_w.as_ptr(),
            null(),
            null(),
            null(),
            flags,
        );
        if request.is_null() {
            WinHttpCloseHandle(connect);
            WinHttpCloseHandle(session);
            return Err("ai");
        }
        let policy = WINHTTP_OPTION_REDIRECT_POLICY_NEVER;
        let _ = WinHttpSetOption(
            request,
            WINHTTP_OPTION_REDIRECT_POLICY,
            (&policy as *const u32).cast(),
            4,
        );
        let sent = WinHttpSendRequest(
            request,
            headers_w.as_ptr(),
            u32::MAX,
            body.as_ptr().cast(),
            body.len() as u32,
            body.len() as u32,
            0,
        ) != 0
            && WinHttpReceiveResponse(request, null_mut()) != 0;
        let mut status = 0u32;
        let mut status_len = 4u32;
        let mut text = Vec::new();
        let mut ok = sent
            && WinHttpQueryHeaders(
                request,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                null(),
                (&mut status as *mut u32).cast(),
                &mut status_len,
                null_mut(),
            ) != 0
            && (200..300).contains(&status);
        while ok {
            if cancel.load(Ordering::SeqCst) {
                ok = false;
                break;
            }
            let mut buf = [0u8; 4096];
            let mut read = 0u32;
            if WinHttpReadData(
                request,
                buf.as_mut_ptr().cast(),
                buf.len() as u32,
                &mut read,
            ) == 0
            {
                ok = false;
                break;
            }
            if read == 0 {
                break;
            }
            if text.len() + read as usize > MAX_BODY {
                ok = false;
                break;
            }
            if on_chunk(&buf[..read as usize]).is_err() {
                ok = false;
                break;
            }
            text.extend_from_slice(&buf[..read as usize]);
        }
        WinHttpCloseHandle(request);
        WinHttpCloseHandle(connect);
        WinHttpCloseHandle(session);
        if cancel.load(Ordering::SeqCst) {
            return Err("stopped");
        }
        if !ok || text.is_empty() {
            return Err("ai");
        }
        Ok(text)
    }
}

#[cfg(target_os = "macos")]
fn get_bytes(url: &str, headers: &str, cancel: &AtomicBool) -> Result<Vec<u8>> {
    use std::ffi::{c_char, c_void, CString};
    extern "C" {
        fn gs_http_get(
            url: *const c_char,
            headers: *const c_char,
            cancel: Option<extern "C" fn(*mut c_void) -> i32>,
            ctx: *mut c_void,
            out: *mut *mut c_char,
            out_len: *mut usize,
        ) -> i32;
        fn free(ptr: *mut c_void);
    }
    extern "C" fn stopped(ctx: *mut c_void) -> i32 {
        i32::from(unsafe { &*(ctx as *const AtomicBool) }.load(Ordering::SeqCst))
    }
    let url = CString::new(url).map_err(|_| "update")?;
    let headers = CString::new(headers).map_err(|_| "update")?;
    let mut raw = std::ptr::null_mut();
    let mut len = 0usize;
    let ok = unsafe {
        gs_http_get(
            url.as_ptr(),
            headers.as_ptr(),
            Some(stopped),
            (cancel as *const AtomicBool).cast_mut().cast(),
            &mut raw,
            &mut len,
        )
    };
    if ok != 0 || raw.is_null() {
        if !raw.is_null() {
            unsafe { free(raw.cast()) };
        }
        return Err("update");
    }
    let bytes = unsafe { std::slice::from_raw_parts(raw.cast::<u8>(), len) }.to_vec();
    unsafe { free(raw.cast()) };
    Ok(bytes)
}

#[cfg(windows)]
fn get_bytes(url: &str, headers: &str, cancel: &AtomicBool) -> Result<Vec<u8>> {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Networking::WinHttp::*;
    let secure = url.starts_with("https://");
    let rest = url.split_once("://").ok_or("update")?.1;
    let host_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let hostport = &rest[..host_end];
    let path = match rest[host_end..].chars().next() {
        Some('/') => rest[host_end..].to_string(),
        Some(_) => format!("/{}", &rest[host_end..]),
        None => "/".to_string(),
    };
    let (host, port) = if let Some(inner) = hostport.strip_prefix('[') {
        let (host, tail) = inner.split_once(']').ok_or("update")?;
        let port = tail
            .strip_prefix(':')
            .and_then(|value| value.parse().ok())
            .unwrap_or(if secure { 443 } else { 80 });
        (host.to_string(), port)
    } else if let Some((host, port)) = hostport.rsplit_once(':') {
        (host.to_string(), port.parse().map_err(|_| "update")?)
    } else {
        (hostport.to_string(), if secure { 443 } else { 80 })
    };
    let wide = |text: &str| {
        text.encode_utf16()
            .chain(std::iter::once(0))
            .collect::<Vec<u16>>()
    };
    let agent = wide("GlowSnip");
    let host_w = wide(&host);
    let path_w = wide(&path);
    let verb = wide("GET");
    let mut header_text = String::new();
    if !headers.is_empty() {
        header_text.push_str(&headers.replace('\n', "\r\n"));
        header_text.push_str("\r\n");
    }
    let headers_w = wide(&header_text);
    unsafe {
        let session = WinHttpOpen(
            agent.as_ptr(),
            WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
            null(),
            null(),
            0,
        );
        if session.is_null() {
            return Err("update");
        }
        let _ = WinHttpSetTimeouts(session, 15000, 15000, 30000, 30000);
        let connect = WinHttpConnect(session, host_w.as_ptr(), port, 0);
        if connect.is_null() {
            WinHttpCloseHandle(session);
            return Err("update");
        }
        let flags = if secure { WINHTTP_FLAG_SECURE } else { 0 };
        let request = WinHttpOpenRequest(
            connect,
            verb.as_ptr(),
            path_w.as_ptr(),
            null(),
            null(),
            null(),
            flags,
        );
        if request.is_null() {
            WinHttpCloseHandle(connect);
            WinHttpCloseHandle(session);
            return Err("update");
        }
        let policy = WINHTTP_OPTION_REDIRECT_POLICY_DISALLOW_HTTPS_TO_HTTP;
        let _ = WinHttpSetOption(
            request,
            WINHTTP_OPTION_REDIRECT_POLICY,
            (&policy as *const u32).cast(),
            4,
        );
        let sent = WinHttpSendRequest(
            request,
            if header_text.is_empty() {
                null()
            } else {
                headers_w.as_ptr()
            },
            if header_text.is_empty() { 0 } else { u32::MAX },
            null(),
            0,
            0,
            0,
        ) != 0
            && WinHttpReceiveResponse(request, null_mut()) != 0;
        let mut status = 0u32;
        let mut status_len = 4u32;
        let mut text = Vec::new();
        let mut ok = sent
            && WinHttpQueryHeaders(
                request,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                null(),
                (&mut status as *mut u32).cast(),
                &mut status_len,
                null_mut(),
            ) != 0
            && (200..300).contains(&status);
        while ok {
            if cancel.load(Ordering::SeqCst) {
                ok = false;
                break;
            }
            let mut buf = [0u8; 4096];
            let mut read = 0u32;
            if WinHttpReadData(
                request,
                buf.as_mut_ptr().cast(),
                buf.len() as u32,
                &mut read,
            ) == 0
            {
                ok = false;
                break;
            }
            if read == 0 {
                break;
            }
            if text.len() + read as usize > MAX_BODY {
                ok = false;
                break;
            }
            text.extend_from_slice(&buf[..read as usize]);
        }
        WinHttpCloseHandle(request);
        WinHttpCloseHandle(connect);
        WinHttpCloseHandle(session);
        if !ok || text.is_empty() {
            return Err("update");
        }
        Ok(text)
    }
}

pub fn exchange(
    method: &str,
    url: &str,
    headers: &[(&str, &str)],
    body: Option<&str>,
    cancel: &AtomicBool,
) -> Result<(u16, String)> {
    let packed = headers
        .iter()
        .map(|(name, value)| format!("{name}: {value}"))
        .collect::<Vec<_>>()
        .join("\n");
    let (status, bytes) = exchange_bytes(method, url, &packed, body, cancel)?;
    if bytes.len() > MAX_BODY {
        return Err("account");
    }
    let text = String::from_utf8(bytes).map_err(|_| "account")?;
    Ok((status, text))
}

#[cfg(target_os = "macos")]
fn exchange_bytes(
    method: &str,
    url: &str,
    headers: &str,
    body: Option<&str>,
    cancel: &AtomicBool,
) -> Result<(u16, Vec<u8>)> {
    use std::ffi::{c_char, c_void, CString};
    extern "C" {
        fn gs_http_exchange(
            method: *const c_char,
            url: *const c_char,
            headers: *const c_char,
            body: *const c_char,
            cancel: Option<extern "C" fn(*mut c_void) -> i32>,
            ctx: *mut c_void,
            out: *mut *mut c_char,
            out_len: *mut usize,
            status: *mut i32,
        ) -> i32;
        fn free(ptr: *mut c_void);
    }
    extern "C" fn stopped(ctx: *mut c_void) -> i32 {
        i32::from(unsafe { &*(ctx as *const AtomicBool) }.load(Ordering::SeqCst))
    }
    let method = CString::new(method).map_err(|_| "account")?;
    let url = CString::new(url).map_err(|_| "aiUrl")?;
    let headers = CString::new(headers).map_err(|_| "account")?;
    let body_c = body.map(CString::new).transpose().map_err(|_| "account")?;
    let mut raw = std::ptr::null_mut();
    let mut len = 0usize;
    let mut status = 0i32;
    let ok = unsafe {
        gs_http_exchange(
            method.as_ptr(),
            url.as_ptr(),
            headers.as_ptr(),
            body_c
                .as_ref()
                .map(|value| value.as_ptr())
                .unwrap_or(std::ptr::null()),
            Some(stopped),
            (cancel as *const AtomicBool).cast_mut().cast(),
            &mut raw,
            &mut len,
            &mut status,
        )
    };
    if cancel.load(Ordering::SeqCst) {
        if !raw.is_null() {
            unsafe { free(raw.cast()) };
        }
        return Err("stopped");
    }
    if ok != 0 {
        if !raw.is_null() {
            unsafe { free(raw.cast()) };
        }
        return Err("account");
    }
    let bytes = if raw.is_null() {
        Vec::new()
    } else {
        let bytes = unsafe { std::slice::from_raw_parts(raw.cast::<u8>(), len) }.to_vec();
        unsafe { free(raw.cast()) };
        bytes
    };
    Ok((status as u16, bytes))
}

#[cfg(windows)]
fn exchange_bytes(
    method: &str,
    url: &str,
    headers: &str,
    body: Option<&str>,
    cancel: &AtomicBool,
) -> Result<(u16, Vec<u8>)> {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Networking::WinHttp::*;
    let secure = url.starts_with("https://");
    let rest = url.split_once("://").ok_or("aiUrl")?.1;
    let host_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let hostport = &rest[..host_end];
    let path = match rest[host_end..].chars().next() {
        Some('/') => rest[host_end..].to_string(),
        Some(_) => format!("/{}", &rest[host_end..]),
        None => "/".to_string(),
    };
    let (host, port) = if let Some(inner) = hostport.strip_prefix('[') {
        let (host, tail) = inner.split_once(']').ok_or("aiUrl")?;
        let port = tail
            .strip_prefix(':')
            .and_then(|value| value.parse().ok())
            .unwrap_or(if secure { 443 } else { 80 });
        (host.to_string(), port)
    } else if let Some((host, port)) = hostport.rsplit_once(':') {
        (host.to_string(), port.parse().map_err(|_| "aiUrl")?)
    } else {
        (hostport.to_string(), if secure { 443 } else { 80 })
    };
    let wide = |text: &str| {
        text.encode_utf16()
            .chain(std::iter::once(0))
            .collect::<Vec<u16>>()
    };
    let agent = wide("GlowSnip");
    let host_w = wide(&host);
    let path_w = wide(&path);
    let verb = wide(method);
    let mut header_text = String::new();
    if body.is_some() {
        header_text.push_str("Content-Type: application/json\r\n");
    }
    if !headers.is_empty() {
        header_text.push_str(&headers.replace('\n', "\r\n"));
        header_text.push_str("\r\n");
    }
    let headers_w = wide(&header_text);
    let body_bytes = body.unwrap_or("").as_bytes();
    unsafe {
        let session = WinHttpOpen(
            agent.as_ptr(),
            WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
            null(),
            null(),
            0,
        );
        if session.is_null() {
            return Err("account");
        }
        let connect = WinHttpConnect(session, host_w.as_ptr(), port, 0);
        if connect.is_null() {
            WinHttpCloseHandle(session);
            return Err("account");
        }
        let flags = if secure { WINHTTP_FLAG_SECURE } else { 0 };
        let request = WinHttpOpenRequest(
            connect,
            verb.as_ptr(),
            path_w.as_ptr(),
            null(),
            null(),
            null(),
            flags,
        );
        if request.is_null() {
            WinHttpCloseHandle(connect);
            WinHttpCloseHandle(session);
            return Err("account");
        }
        let policy = WINHTTP_OPTION_REDIRECT_POLICY_NEVER;
        let _ = WinHttpSetOption(
            request,
            WINHTTP_OPTION_REDIRECT_POLICY,
            (&policy as *const u32).cast(),
            4,
        );
        let sent = WinHttpSendRequest(
            request,
            if header_text.is_empty() {
                null()
            } else {
                headers_w.as_ptr()
            },
            if header_text.is_empty() { 0 } else { u32::MAX },
            if body.is_some() {
                body_bytes.as_ptr().cast()
            } else {
                null()
            },
            body_bytes.len() as u32,
            body_bytes.len() as u32,
            0,
        ) != 0
            && WinHttpReceiveResponse(request, null_mut()) != 0;
        let mut status = 0u32;
        let mut status_len = 4u32;
        let mut text = Vec::new();
        let mut ok = sent
            && WinHttpQueryHeaders(
                request,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                null(),
                (&mut status as *mut u32).cast(),
                &mut status_len,
                null_mut(),
            ) != 0;
        while ok {
            if cancel.load(Ordering::SeqCst) {
                ok = false;
                break;
            }
            let mut buf = [0u8; 4096];
            let mut read = 0u32;
            if WinHttpReadData(
                request,
                buf.as_mut_ptr().cast(),
                buf.len() as u32,
                &mut read,
            ) == 0
            {
                ok = false;
                break;
            }
            if read == 0 {
                break;
            }
            if text.len() + read as usize > MAX_BODY {
                ok = false;
                break;
            }
            text.extend_from_slice(&buf[..read as usize]);
        }
        WinHttpCloseHandle(request);
        WinHttpCloseHandle(connect);
        WinHttpCloseHandle(session);
        if cancel.load(Ordering::SeqCst) {
            return Err("stopped");
        }
        if !ok {
            return Err("account");
        }
        Ok((status as u16, text))
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
fn exchange_bytes(
    _method: &str,
    _url: &str,
    _headers: &str,
    _body: Option<&str>,
    _cancel: &AtomicBool,
) -> Result<(u16, Vec<u8>)> {
    Err("account")
}

#[cfg(not(any(target_os = "macos", windows)))]
fn get_bytes(_url: &str, _headers: &str, _cancel: &AtomicBool) -> Result<Vec<u8>> {
    Err("update")
}

#[cfg(not(any(target_os = "macos", windows)))]
fn post_bytes(
    _url: &str,
    _headers: &str,
    _body: &str,
    _cancel: &AtomicBool,
    _on_chunk: &mut dyn FnMut(&[u8]) -> Result<()>,
) -> Result<Vec<u8>> {
    Err("ai")
}
