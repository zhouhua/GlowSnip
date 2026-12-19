use crate::session::Result;

const MAX_TEXT: usize = 100_000;
const MAX_BODY: usize = 200_000;
const LANGS: [&str; 8] = ["auto", "zh", "en", "ja", "ko", "fr", "de", "es"];

pub fn language(code: &str, allow_auto: bool) -> Result<&str> {
    if LANGS.contains(&code) && (allow_auto || code != "auto") {
        Ok(code)
    } else {
        Err("translate")
    }
}

/// HTTPS anywhere, or plain HTTP only on this machine.
pub fn endpoint(url: &str) -> Result<&str> {
    let url = url.trim();
    if url.len() < 8 || url.len() > 500 || url.contains('@') || url.chars().any(char::is_whitespace)
    {
        return Err("translateUrl");
    }
    let rest = if let Some(rest) = url.strip_prefix("https://") {
        rest
    } else if let Some(rest) = url.strip_prefix("http://") {
        let host = rest.split(['/', '?', '#']).next().unwrap_or("");
        let loopback = host == "localhost"
            || host.starts_with("localhost:")
            || host == "127.0.0.1"
            || host.starts_with("127.0.0.1:")
            || host == "[::1]"
            || host.starts_with("[::1]:");
        if !loopback {
            return Err("translateUrl");
        }
        rest
    } else {
        return Err("translateUrl");
    };
    if rest.is_empty() || rest.starts_with('/') {
        return Err("translateUrl");
    }
    Ok(url)
}

pub fn payload(text: &str, source: &str, target: &str, key: &str) -> Result<String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("empty");
    }
    if text.chars().count() > MAX_TEXT {
        return Err("translate");
    }
    let source = language(source, true)?;
    let target = language(target, false)?;
    let mut body = serde_json::json!({
        "q": text,
        "source": source,
        "target": target,
        "format": "text",
    });
    if !key.is_empty() {
        body["api_key"] = serde_json::Value::String(key.to_string());
    }
    serde_json::to_string(&body).map_err(|_| "translate")
}

pub fn translated(body: &str) -> Result<String> {
    let value: serde_json::Value = serde_json::from_str(body).map_err(|_| "translate")?;
    let text = value
        .get("translatedText")
        .or_else(|| value.get("text"))
        .and_then(|item| item.as_str())
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .ok_or("translate")?;
    if text.chars().count() > MAX_TEXT {
        return Err("translate");
    }
    Ok(text.to_string())
}

pub fn post(url: &str, body: &str) -> Result<String> {
    let url = endpoint(url)?;
    let text = post_bytes(url, body)?;
    if text.len() > MAX_BODY {
        return Err("translate");
    }
    translated(&text)
}

#[cfg(target_os = "macos")]
fn post_bytes(url: &str, body: &str) -> Result<String> {
    use std::ffi::{c_char, c_void, CString};
    extern "C" {
        fn gs_http_post(url: *const c_char, body: *const c_char) -> *mut c_char;
        fn free(ptr: *mut c_void);
    }
    let url = CString::new(url).map_err(|_| "translateUrl")?;
    let body = CString::new(body).map_err(|_| "translate")?;
    let raw = unsafe { gs_http_post(url.as_ptr(), body.as_ptr()) };
    if raw.is_null() {
        return Err("translate");
    }
    let text = unsafe { std::ffi::CStr::from_ptr(raw) }
        .to_str()
        .map_err(|_| "translate")?
        .to_string();
    unsafe { free(raw.cast()) };
    Ok(text)
}

#[cfg(windows)]
fn post_bytes(url: &str, body: &str) -> Result<String> {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Networking::WinHttp::*;
    let secure = url.starts_with("https://");
    let rest = url.split_once("://").ok_or("translateUrl")?.1;
    let host_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let hostport = &rest[..host_end];
    let path = match rest[host_end..].chars().next() {
        Some('/') => rest[host_end..].to_string(),
        Some(_) => format!("/{}", &rest[host_end..]),
        None => "/".to_string(),
    };
    let (host, port) = if let Some(inner) = hostport.strip_prefix('[') {
        let (host, tail) = inner.split_once(']').ok_or("translateUrl")?;
        let port = tail
            .strip_prefix(':')
            .and_then(|value| value.parse().ok())
            .unwrap_or(if secure { 443 } else { 80 });
        (host.to_string(), port)
    } else if let Some((host, port)) = hostport.rsplit_once(':') {
        (host.to_string(), port.parse().map_err(|_| "translateUrl")?)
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
    let headers = wide("Content-Type: application/json\r\n");
    unsafe {
        let session = WinHttpOpen(
            agent.as_ptr(),
            WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
            null(),
            null(),
            0,
        );
        if session.is_null() {
            return Err("translate");
        }
        let _ = WinHttpSetTimeouts(session, 15000, 15000, 15000, 15000);
        let connect = WinHttpConnect(session, host_w.as_ptr(), port, 0);
        if connect.is_null() {
            WinHttpCloseHandle(session);
            return Err("translate");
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
            return Err("translate");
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
            headers.as_ptr(),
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
            return Err("translate");
        }
        String::from_utf8(text).map_err(|_| "translate")
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
fn post_bytes(_url: &str, _body: &str) -> Result<String> {
    Err("translate")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_https_or_loopback_http_is_accepted() {
        assert!(endpoint("https://translate.example/api").is_ok());
        assert!(endpoint("http://127.0.0.1:5000/translate").is_ok());
        assert!(endpoint("http://localhost/translate").is_ok());
        assert_eq!(
            endpoint("http://translate.example/api"),
            Err("translateUrl")
        );
        assert_eq!(
            endpoint("https://user@translate.example/api"),
            Err("translateUrl")
        );
        assert_eq!(endpoint("ftp://127.0.0.1/translate"), Err("translateUrl"));
    }

    #[test]
    fn request_carries_text_and_languages_only() {
        let body = payload("遮住之后的句子", "auto", "en", "").unwrap();
        let value: serde_json::Value = serde_json::from_str(&body).unwrap();
        let object = value.as_object().unwrap();
        assert_eq!(object.len(), 4);
        assert_eq!(object["q"], "遮住之后的句子");
        assert_eq!(object["source"], "auto");
        assert_eq!(object["target"], "en");
        assert_eq!(object["format"], "text");
        assert!(object.get("image").is_none());
        assert!(object.get("api_key").is_none());
        let keyed = payload("hello", "en", "zh", "secret").unwrap();
        assert!(keyed.contains("\"api_key\":\"secret\""));
        assert_eq!(payload("   ", "auto", "en", ""), Err("empty"));
        assert_eq!(payload("hello", "auto", "auto", ""), Err("translate"));
    }

    #[test]
    fn response_reads_translated_text_and_rejects_empty() {
        assert_eq!(
            translated(r#"{"translatedText":"Hello"}"#).unwrap(),
            "Hello"
        );
        assert_eq!(translated(r#"{"text":"你好"}"#).unwrap(), "你好");
        assert_eq!(translated(r#"{"translatedText":"  "}"#), Err("translate"));
        assert_eq!(translated("not json"), Err("translate"));
    }
}
