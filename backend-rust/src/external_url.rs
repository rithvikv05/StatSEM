/// Open only the schemes used for documentation and support links.
pub fn open_external(url: &str) -> Result<(), String> {
    let allowed = ["https://", "http://", "mailto:"].iter().any(|prefix| {
        url.get(..prefix.len())
            .is_some_and(|value| value.eq_ignore_ascii_case(prefix))
            && url.len() > prefix.len()
    });
    if !allowed || url.chars().any(|character| character.is_control()) {
        return Err("Only HTTP, HTTPS and mail links are supported".into());
    }

    #[cfg(target_os = "macos")]
    return std::process::Command::new("open")
        .arg(url)
        .spawn()
        .map(|_| ())
        .map_err(|error| error.to_string());

    #[cfg(target_os = "linux")]
    return std::process::Command::new("xdg-open")
        .arg(url)
        .spawn()
        .map(|_| ())
        .map_err(|error| error.to_string());

    #[cfg(target_os = "windows")]
    {
        #[link(name = "shell32")]
        extern "system" {
            fn ShellExecuteW(
                window: *mut std::ffi::c_void,
                operation: *const u16,
                file: *const u16,
                parameters: *const u16,
                directory: *const u16,
                show: i32,
            ) -> isize;
        }
        let address: Vec<_> = url.encode_utf16().chain(std::iter::once(0)).collect();
        let operation = [111_u16, 112, 101, 110, 0]; // open
                                                     // SAFETY: The two strings are NUL-terminated and live through the call.
                                                     // All optional parameters are null. The address is passed directly, without a command shell.
        let result = unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                operation.as_ptr(),
                address.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                1,
            )
        };
        if result <= 32 {
            return Err(format!("Could not open external link ({result})"));
        }
        return Ok(());
    }

    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    Err("Opening external links is unavailable on this platform".into())
}
