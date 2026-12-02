//! Which application is under the mouse pointer: where a font dragged out of Typeshelf lands.
//! Only the name of the application is read, never the content of its windows.

/// The name of the application owning the window under the pointer: its display name on macOS, the
/// name of its program (without `.exe`) on Windows. `None` when it cannot be told (Linux, no window).
pub fn app_under_cursor() -> Option<String> {
    platform::app_under_cursor()
}

#[cfg(target_os = "macos")]
mod platform {
    use core_foundation::array::{CFArray, CFArrayRef};
    use core_foundation::base::{CFRelease, TCFType};
    use core_foundation::dictionary::{CFDictionary, CFDictionaryRef};
    use core_foundation::number::CFNumber;
    use core_foundation::string::CFString;
    use std::ffi::c_void;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct CGPoint {
        x: f64,
        y: f64,
    }

    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGEventCreate(source: *const c_void) -> *const c_void;
        fn CGEventGetLocation(event: *const c_void) -> CGPoint;
        fn CGWindowListCopyWindowInfo(option: u32, relative_to: u32) -> CFArrayRef;
    }

    /// kCGWindowListOptionOnScreenOnly: the windows shown, the front one first.
    const ON_SCREEN: u32 = 1;

    type Dict = CFDictionary<*const c_void, *const c_void>;

    fn value(dict: &Dict, key: &str) -> Option<*const c_void> {
        let key = CFString::new(key);
        dict.find(key.as_concrete_TypeRef() as *const c_void).map(|v| *v)
    }

    fn number(dict: &Dict, key: &str) -> Option<f64> {
        let raw = value(dict, key)?;
        unsafe { CFNumber::wrap_under_get_rule(raw as _) }.to_f64()
    }

    pub fn app_under_cursor() -> Option<String> {
        unsafe {
            let event = CGEventCreate(std::ptr::null());
            if event.is_null() {
                return None;
            }
            let point = CGEventGetLocation(event);
            CFRelease(event);
            let list = CGWindowListCopyWindowInfo(ON_SCREEN, 0);
            if list.is_null() {
                return None;
            }
            let windows: CFArray<*const c_void> = CFArray::wrap_under_create_rule(list);
            for window in windows.iter() {
                let dict: Dict = CFDictionary::wrap_under_get_rule(*window as CFDictionaryRef);
                // Layer 0 is the ordinary windows: the menu bar, the Dock and overlays are above it.
                if number(&dict, "kCGWindowLayer") != Some(0.0) {
                    continue;
                }
                let Some(bounds) = value(&dict, "kCGWindowBounds") else { continue };
                let bounds: Dict = CFDictionary::wrap_under_get_rule(bounds as CFDictionaryRef);
                let (Some(x), Some(y), Some(w), Some(h)) =
                    (number(&bounds, "X"), number(&bounds, "Y"), number(&bounds, "Width"), number(&bounds, "Height"))
                else {
                    continue;
                };
                if point.x >= x && point.x < x + w && point.y >= y && point.y < y + h {
                    let owner = value(&dict, "kCGWindowOwnerName")?;
                    return Some(CFString::wrap_under_get_rule(owner as _).to_string());
                }
            }
            None
        }
    }
}

#[cfg(windows)]
mod platform {
    use windows_sys::Win32::Foundation::{CloseHandle, POINT};
    use windows_sys::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION};
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetAncestor, GetCursorPos, GetWindowThreadProcessId, WindowFromPoint, GA_ROOT};

    pub fn app_under_cursor() -> Option<String> {
        unsafe {
            let mut point = POINT { x: 0, y: 0 };
            if GetCursorPos(&mut point) == 0 {
                return None;
            }
            let window = WindowFromPoint(point);
            if window.is_null() {
                return None;
            }
            let root = GetAncestor(window, GA_ROOT);
            let mut pid = 0u32;
            GetWindowThreadProcessId(if root.is_null() { window } else { root }, &mut pid);
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if process.is_null() {
                return None;
            }
            let mut name = [0u16; 1024];
            let mut len = name.len() as u32;
            let ok = QueryFullProcessImageNameW(process, 0, name.as_mut_ptr(), &mut len);
            CloseHandle(process);
            if ok == 0 {
                return None;
            }
            let path = String::from_utf16_lossy(&name[..len as usize]);
            let file = path.rsplit(['\\', '/']).next()?;
            Some(file.strip_suffix(".exe").or_else(|| file.strip_suffix(".EXE")).unwrap_or(file).to_string())
        }
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
mod platform {
    pub fn app_under_cursor() -> Option<String> {
        None
    }
}

#[cfg(test)]
mod tests {
    /// Needs a screen: run by hand with `cargo test -- --ignored shows_the_app_under_the_pointer --nocapture`.
    #[test]
    #[ignore = "needs a desktop session"]
    fn shows_the_app_under_the_pointer() {
        println!("under the pointer: {:?}", super::app_under_cursor());
    }
}
