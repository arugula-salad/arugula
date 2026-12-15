//! The microphone for a call (Arugula #2045): whether macOS lets the app
//! have it, and its pane in System Settings. When macOS has the
//! microphone off for Arugula, the webview's `getUserMedia` fails with
//! `NotAllowedError` whatever the app's own handler says, and the call
//! bar offers to open the pane (web/src/shared/chat/call-bar.tsx).

/// System Settings → Privacy & Security → Microphone. The only place
/// `mic_settings` opens.
#[cfg(target_os = "macos")]
const SETTINGS: &str = "x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone";

/// What macOS says of the app and the microphone: `granted`, `denied`
/// (turned off in System Settings), `restricted` (by a profile, which the
/// person can't change), `undetermined` (never asked); `unknown` off macOS.
#[tauri::command]
pub fn mic_access() -> &'static str {
    access()
}

/// Open the Microphone pane of System Settings. macOS only.
#[tauri::command]
pub fn mic_settings() -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        super::open_with_system(&SETTINGS.parse().map_err(|e| format!("{e}"))?);
        Ok(())
    }
    #[cfg(not(target_os = "macos"))]
    Err("only on macOS".into())
}

#[cfg(target_os = "macos")]
#[link(name = "AVFoundation", kind = "framework")]
unsafe extern "C" {}

/// `[AVCaptureDevice authorizationStatusForMediaType:AVMediaTypeAudio]`.
#[cfg(target_os = "macos")]
fn access() -> &'static str {
    use objc2::msg_send;
    use objc2::runtime::AnyClass;
    use objc2_foundation::NSString;
    let Some(device) = AnyClass::get(c"AVCaptureDevice") else { return "unknown" };
    // AVMediaTypeAudio's value.
    let audio = NSString::from_str("soun");
    // SAFETY: a class method taking an AVMediaType (an NSString) and
    // answering an AVAuthorizationStatus (an NSInteger).
    let status: isize = unsafe { msg_send![device, authorizationStatusForMediaType: &*audio] };
    status_words(status)
}

#[cfg(not(target_os = "macos"))]
fn access() -> &'static str {
    "unknown"
}

/// AVAuthorizationStatus, in words.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn status_words(status: isize) -> &'static str {
    match status {
        0 => "undetermined",
        1 => "restricted",
        2 => "denied",
        3 => "granted",
        _ => "unknown",
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn macos_says_whether_the_app_has_the_microphone() {
        assert_eq!(super::status_words(0), "undetermined");
        assert_eq!(super::status_words(1), "restricted");
        assert_eq!(super::status_words(2), "denied");
        assert_eq!(super::status_words(3), "granted");
        assert_eq!(super::status_words(9), "unknown");
        // On this Mac (or anywhere), it answers one of them and never panics.
        assert!(["undetermined", "restricted", "denied", "granted", "unknown"].contains(&super::mic_access()));
    }
}
