use crate::session::Result;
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
