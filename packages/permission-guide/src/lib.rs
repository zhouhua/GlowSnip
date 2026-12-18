//! Native permission guidance for an AppKit host. All operations run on the main thread.
//! Only call `open_settings` in response to an explicit user action.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Permission {
    ScreenRecording = 0,
    #[cfg(feature = "accessibility")]
    Accessibility = 1,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Unsupported,
    Required,
    Guiding,
    Granted,
}

impl Status {
    /// Stable values for frontend adapters, independent of the display language.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Unsupported => "unsupported",
            Self::Required => "required",
            Self::Guiding => "guiding",
            Self::Granted => "granted",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    WrongThread,
    OpenFailed,
    UnexpectedStatus,
}

#[cfg(target_os = "macos")]
extern "C" {
    fn MPGReadStatus(permission: Permission) -> i32;
    fn MPGOpenSettings(permission: Permission) -> i32;
    fn MPGDismiss(permission: Permission) -> i32;
}

#[cfg(any(target_os = "macos", test))]
fn decode(value: i32) -> Result<Status, Error> {
    match value {
        -2 => Err(Error::WrongThread),
        -1 => Err(Error::OpenFailed),
        0 => Ok(Status::Unsupported),
        1 => Ok(Status::Required),
        2 => Ok(Status::Guiding),
        3 => Ok(Status::Granted),
        _ => Err(Error::UnexpectedStatus),
    }
}

impl Permission {
    /// Check permission without prompting or opening Settings.
    pub fn status(self) -> Result<Status, Error> {
        #[cfg(target_os = "macos")]
        return decode(unsafe { MPGReadStatus(self) });
        #[cfg(not(target_os = "macos"))]
        Ok(Status::Unsupported)
    }

    /// Open Settings. Only a packaged, unauthorized app gets a drag assistant.
    pub fn open_settings(self) -> Result<Status, Error> {
        #[cfg(target_os = "macos")]
        return decode(unsafe { MPGOpenSettings(self) });
        #[cfg(not(target_os = "macos"))]
        Ok(Status::Unsupported)
    }

    /// Dismiss this permission's panel without changing the system setting.
    pub fn dismiss(self) -> Result<Status, Error> {
        #[cfg(target_os = "macos")]
        return decode(unsafe { MPGDismiss(self) });
        #[cfg(not(target_os = "macos"))]
        Ok(Status::Unsupported)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_is_not_a_boolean_success_code() {
        assert_eq!(decode(0), Ok(Status::Unsupported));
        assert_eq!(decode(1), Ok(Status::Required));
        assert_eq!(decode(2), Ok(Status::Guiding));
        assert_eq!(decode(3), Ok(Status::Granted));
        assert_eq!(decode(-1), Err(Error::OpenFailed));
        assert_eq!(decode(-2), Err(Error::WrongThread));
        assert_eq!(decode(4), Err(Error::UnexpectedStatus));
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn rejects_background_calls_before_touching_system_ui() {
        std::thread::spawn(|| {
            let p = Permission::ScreenRecording;
            assert_eq!(p.status(), Err(Error::WrongThread));
            assert_eq!(p.open_settings(), Err(Error::WrongThread));
            assert_eq!(p.dismiss(), Err(Error::WrongThread));
        })
        .join()
        .unwrap();
    }
}
