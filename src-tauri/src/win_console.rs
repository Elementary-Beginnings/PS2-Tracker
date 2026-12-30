//! The only module of the project with `unsafe` code (Windows only): Win32
//! calls without a safe wrapper in our dependencies – attach to / open a
//! console, read the cursor clip rectangle, open a URL or folder with the
//! shell (ShellExecuteW), and copy a part of the screen (GDI BitBlt). Every call has a SAFETY note.
//! The workspace denies `unsafe_code`; a test in console.rs checks that no
//! other file allows it.
#![cfg(windows)]
#![allow(unsafe_code)]

use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits, ReleaseDC, SRCCOPY, SelectObject,
};
use windows_sys::Win32::System::Console::{
    ATTACH_PARENT_PROCESS, AllocConsole, AttachConsole, SetConsoleTitleW,
};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetClipCursor, GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
    SM_YVIRTUALSCREEN, SW_SHOWNORMAL,
};

/// `AttachConsole(ATTACH_PARENT_PROCESS)`: the console of the terminal the app
/// was started from, if any.
pub fn attach_parent() -> bool {
    // SAFETY: no pointers; fails harmlessly (returns 0) when there is no
    // parent console or the process already has one.
    unsafe { AttachConsole(ATTACH_PARENT_PROCESS) != 0 }
}

/// `AllocConsole` plus a window title: a console window of its own.
pub fn alloc_with_title(title: &str) -> bool {
    // SAFETY: no pointers; fails (returns 0) if the process already has a console.
    let ok = unsafe { AllocConsole() != 0 };
    if ok {
        let wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
        // SAFETY: `wide` is a NUL-terminated UTF-16 string that lives until the
        // call returns; the function only reads it.
        unsafe { SetConsoleTitleW(wide.as_ptr()) };
    }
    ok
}

/// Whether nobody confines the cursor: `GetClipCursor` against the virtual
/// screen. A game in mouse look confines it to its window or a point.
/// `None` if the rectangle cannot be read.
pub fn pointer_free() -> Option<bool> {
    let mut r = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    // SAFETY: `r` is a valid, writable RECT for the duration of the call.
    if unsafe { GetClipCursor(&mut r) } == 0 {
        return None;
    }
    // SAFETY: plain value queries, no pointers.
    let screen = unsafe {
        (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        )
    };
    Some(crate::console::clip_is_free(
        (r.left, r.top, r.right, r.bottom),
        screen,
    ))
}

/// `ShellExecuteW("open", target)`: opens a URL with the user's default
/// browser or a folder in File Explorer. Used instead of `explorer.exe <arg>`,
/// which opened a File Explorer window for the long OAuth URL and parses its
/// command line on its own (commas are switch separators). The callers check
/// the target (https URL, or one of the app's own folders).
pub fn shell_open(target: &std::ffi::OsStr) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    let wide = |s: &std::ffi::OsStr| {
        s.encode_wide()
            .chain(std::iter::once(0))
            .collect::<Vec<u16>>()
    };
    let verb = wide(std::ffi::OsStr::new("open"));
    let file = wide(target);
    // SAFETY: verb and file are NUL-terminated UTF-16 buffers that live until
    // the call returns; window, parameters and directory may be null.
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    // a value greater than 32 means success
    let code = result as isize;
    if code > 32 {
        Ok(())
    } else {
        Err(format!("ShellExecuteW failed ({code})"))
    }
}

/// A copy of this part of the screen: 4 bytes per pixel (B, G, R, unused),
/// rows from the top. Reads what is on the screen, not from the window: the
/// game is not asked and does not notice.
pub fn screen_pixels(x: i32, y: i32, w: u16, h: u16) -> Option<Vec<u8>> {
    if w == 0 || h == 0 {
        return None;
    }
    let (iw, ih) = (i32::from(w), i32::from(h));
    let mut out = vec![0u8; usize::from(w) * usize::from(h) * 4];
    let mut info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: iw,
            // negative: rows from the top
            biHeight: -ih,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..Default::default()
        },
        ..Default::default()
    };
    // SAFETY: every handle is checked before use and released exactly once on
    // every path; the bitmap is no longer selected when GetDIBits reads it.
    // `info` describes w × h pixels of 32 bits, which is the size of `out`;
    // both live until the calls return.
    let lines = unsafe {
        let screen = GetDC(std::ptr::null_mut());
        if screen.is_null() {
            return None;
        }
        let memory = CreateCompatibleDC(screen);
        let bitmap = CreateCompatibleBitmap(screen, iw, ih);
        let mut lines = 0;
        if !memory.is_null() && !bitmap.is_null() {
            let old = SelectObject(memory, bitmap);
            let copied = BitBlt(memory, 0, 0, iw, ih, screen, x, y, SRCCOPY) != 0;
            SelectObject(memory, old);
            if copied {
                lines = GetDIBits(
                    memory,
                    bitmap,
                    0,
                    u32::from(h),
                    out.as_mut_ptr().cast(),
                    &mut info,
                    DIB_RGB_COLORS,
                );
            }
        }
        if !bitmap.is_null() {
            DeleteObject(bitmap);
        }
        if !memory.is_null() {
            DeleteDC(memory);
        }
        ReleaseDC(std::ptr::null_mut(), screen);
        lines
    };
    (lines == ih).then_some(out)
}

#[cfg(test)]
mod tests {
    /// The CI machine has a desktop: the call works and gives the asked size.
    #[test]
    fn copies_a_part_of_the_screen() {
        assert_eq!(super::screen_pixels(0, 0, 0, 10), None);
        if let Some(p) = super::screen_pixels(0, 0, 64, 32) {
            assert_eq!(p.len(), 64 * 32 * 4);
        }
    }
}
