//! The only place that can change something on the drive, and only into the Recycle Bin.
//! It is reached from one button, which is not there until the user turns it on.

use std::path::PathBuf;

/// The call that Windows offers for this takes no longer paths.
const LONGEST: usize = 259;

/// The paths as Windows wants them: each ends with a zero, and the list with one more.
#[cfg(windows)]
fn list(paths: &[PathBuf]) -> Option<Vec<u16>> {
    use std::os::windows::ffi::OsStrExt;
    let mut all = Vec::new();
    for path in paths {
        let wide: Vec<u16> = path.as_os_str().encode_wide().collect();
        // A relative path, a wildcard or a zero would reach something else.
        if !path.is_absolute() || wide.len() > LONGEST || wide.iter().any(|c| [0, b'*' as u16, b'?' as u16].contains(c)) {
            return None;
        }
        all.extend(wide);
        all.push(0);
    }
    (!all.is_empty()).then(|| {
        all.push(0);
        all
    })
}

/// Moves folders to the Recycle Bin. Windows asks first if one of them does not fit in there.
#[cfg(windows)]
pub fn recycle(paths: &[PathBuf]) -> bool {
    use windows_sys::Win32::UI::Shell::{FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_WANTNUKEWARNING, SHFILEOPSTRUCTW, SHFileOperationW};
    let Some(from) = list(paths) else { return false };
    // SAFETY: a struct of numbers and pointers, for which zero is a value.
    let mut work: SHFILEOPSTRUCTW = unsafe { std::mem::zeroed() };
    work.wFunc = FO_DELETE;
    work.pFrom = from.as_ptr();
    work.fFlags = (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_WANTNUKEWARNING) as u16;
    // SAFETY: the list ends with two zeros and outlives the call.
    let code = unsafe { SHFileOperationW(&mut work) };
    code == 0 && work.fAnyOperationsAborted == 0
}

#[cfg(not(windows))]
pub fn recycle(_: &[PathBuf]) -> bool {
    false
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    // This checks only the list. Nothing is moved.
    #[test]
    fn only_whole_paths_get_on_the_list() {
        let list = |paths: &[&str]| list(&paths.iter().map(PathBuf::from).collect::<Vec<_>>());
        assert_eq!(list(&["C:\\a", "C:\\b"]).unwrap(), "C:\\a\0C:\\b\0\0".encode_utf16().collect::<Vec<_>>());
        for bad in ["target", "C:\\*", "C:\\a\0C:\\b", ""] {
            assert_eq!(list(&["C:\\a", bad]), None, "{bad:?}");
        }
        assert_eq!(list(&[&format!("C:\\{}", "a".repeat(300))]), None);
        assert_eq!(list(&[]), None);
    }
}
