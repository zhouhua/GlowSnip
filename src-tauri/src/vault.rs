use crate::session::{self, Mark, Region, Result, Session};
#[cfg(target_os = "macos")]
pub fn protect(input: &[u8], seal: bool) -> Result<Vec<u8>> {
    extern "C" {
        fn gs_pin_cipher(
            input: *const u8,
            len: usize,
            out: *mut u8,
            capacity: usize,
            seal: bool,
            fixture: bool,
        ) -> isize;
    }
    let mut out = vec![0; input.len() + 28];
    let n = unsafe {
        gs_pin_cipher(
            input.as_ptr(),
            input.len(),
            out.as_mut_ptr(),
            out.len(),
            seal,
            cfg!(any(test, feature = "smoke-test")),
        )
    };
    if n < 0 || n as usize > out.len() {
        return Err("storage");
    }
    out.truncate(n as usize);
    Ok(out)
}
#[cfg(windows)]
pub fn protect(input: &[u8], seal: bool) -> Result<Vec<u8>> {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::{Foundation::LocalFree, Security::Cryptography::*};
    let data = CRYPT_INTEGER_BLOB {
        cbData: input.len().try_into().map_err(|_| "storage")?,
        pbData: input.as_ptr().cast_mut(),
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    unsafe {
        let ok = if seal {
            CryptProtectData(
                &data,
                null(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        } else {
            CryptUnprotectData(
                &data,
                null_mut(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        if ok == 0 || output.pbData.is_null() {
            return Err("storage");
        }
        let bytes = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        LocalFree(output.pbData.cast());
        Ok(bytes)
    }
}

pub fn encode_doc(key: u64, s: &Session) -> Result<Vec<u8>> {
    if s.edit.marks.iter().any(|m| m.tool.is_mask()) {
        return Err("storage");
    }
    let mut payload = serde_json::to_vec(&(key, &s.edit.marks)).map_err(|_| "storage")?;
    payload.push(b'\n');
    payload.extend(session::png(&s.image)?);
    protect(&payload, true)
}
pub fn decode_doc(expected_key: u64, id: u64, input: &[u8]) -> Result<Session> {
    use image::{ImageFormat, ImageReader, Limits};
    let bytes = protect(input, false)?;
    let line = bytes.iter().position(|&c| c == b'\n').ok_or("storage")?;
    let (key, marks): (u64, Vec<Mark>) =
        serde_json::from_slice(&bytes[..line]).map_err(|_| "storage")?;
    if key != expected_key || marks.len() > 512 {
        return Err("storage");
    }
    let mut reader =
        ImageReader::with_format(std::io::Cursor::new(&bytes[line + 1..]), ImageFormat::Png);
    let mut limits = Limits::default();
    limits.max_alloc = Some(320 * 1024 * 1024);
    reader.limits(limits);
    let image = reader.decode().map_err(|_| "storage")?.into_rgba8();
    let (w, h) = image.dimensions();
    if w == 0
        || h == 0
        || w > 64000000 / h
        || marks.iter().any(|m| m.tool.is_mask() || !m.valid(w, h))
    {
        return Err("storage");
    }
    let mut doc = Session::new(id, image);
    doc.edit.region = Some(Region { x: 0, y: 0, w, h });
    doc.edit.marks = marks;
    Ok(doc)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn round_trip_and_tamper() {
        let mut ciphertext = protect(b"fixture pin only", true).unwrap();
        assert_ne!(&ciphertext, b"fixture pin only");
        assert_eq!(protect(&ciphertext, false).unwrap(), b"fixture pin only");
        ciphertext[8] ^= 1;
        assert!(protect(&ciphertext, false).is_err());
    }
}
