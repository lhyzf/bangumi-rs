//! Platform keyboard shortcuts handled at the window root.

/// The modifier state of one key press (the gpui `Modifiers` the renderer
/// adapts this from carries more, but only these four enter a chord).
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Modifiers {
    pub control: bool,
    pub alt: bool,
    pub shift: bool,
    /// Command on macOS, the Windows key elsewhere.
    pub platform: bool,
}

/// Whether `key` with `modifiers` is the platform's copy chord: Cmd+C on
/// macOS, Ctrl+C on Windows and Linux (the shortcut tables of the two system
/// conventions; Argus takes the same split in its bindings). Exactly that
/// chord — Cmd+Shift+C and friends are not copy.
pub fn is_copy_chord(key: &str, modifiers: Modifiers, macos: bool) -> bool {
    if key != "c" {
        return false;
    }
    if macos {
        modifiers.platform && !modifiers.control && !modifiers.alt && !modifiers.shift
    } else {
        modifiers.control && !modifiers.platform && !modifiers.alt && !modifiers.shift
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CMD: Modifiers = Modifiers {
        control: false,
        alt: false,
        shift: false,
        platform: true,
    };
    const CTRL: Modifiers = Modifiers {
        control: true,
        alt: false,
        shift: false,
        platform: false,
    };

    #[test]
    fn copy_is_cmd_c_on_macos() {
        assert!(is_copy_chord("c", CMD, true));
        // Windows Ctrl+C is not the macOS convention: the Mac keeps it free
        // for the terminal's interrupt.
        assert!(!is_copy_chord("c", CTRL, true));
    }

    #[test]
    fn copy_is_ctrl_c_on_windows_and_linux() {
        assert!(is_copy_chord("c", CTRL, false));
        assert!(!is_copy_chord("c", CMD, false));
    }

    #[test]
    fn only_the_plain_chord_counts() {
        // A different key, or the chord with another modifier held.
        let cmd_shift = Modifiers { shift: true, ..CMD };
        let ctrl_alt = Modifiers { alt: true, ..CTRL };
        assert!(!is_copy_chord("x", CMD, true));
        assert!(!is_copy_chord("c", cmd_shift, true));
        assert!(!is_copy_chord("c", ctrl_alt, false));
        assert!(!is_copy_chord("c", Modifiers::default(), true));
        assert!(!is_copy_chord("c", Modifiers::default(), false));
    }
}
