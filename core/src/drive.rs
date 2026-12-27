//! The drives of this computer.

use std::path::Path;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Space {
    pub total: u64,
    pub free: u64,
}

#[cfg(windows)]
fn wide(path: &Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    path.as_os_str().encode_wide().chain([0]).collect()
}

#[cfg(windows)]
pub fn space(path: &Path) -> Option<Space> {
    let (path, mut space) = (wide(path), Space::default());
    let mut all_free = 0;
    // SAFETY: the path ends with a zero and the numbers outlive the call.
    let ok = unsafe { windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(path.as_ptr(), std::ptr::null_mut(), &mut space.total, &mut all_free) };
    space.free = all_free;
    (ok != 0).then_some(space)
}

/// The built-in drives, like `C:\`.
#[cfg(windows)]
pub fn drives() -> Vec<String> {
    use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};
    const FIXED: u32 = 3;
    // SAFETY: neither call takes anything but a path that ends with a zero.
    let all = unsafe { GetLogicalDrives() };
    let names = (0..26u8).filter(|i| all >> i & 1 == 1).map(|i| format!("{}:\\", (b'A' + i) as char));
    names.filter(|name| unsafe { GetDriveTypeW(wide(Path::new(name)).as_ptr()) } == FIXED).collect()
}

#[cfg(not(windows))]
pub fn space(_: &Path) -> Option<Space> {
    None
}

#[cfg(not(windows))]
pub fn drives() -> Vec<String> {
    vec!["/".into()]
}
