use std::io::{self, Write};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;

/// Conservative raw-byte cap for OSC 52 (~74,994 bytes base64-encoded, tmux's default limit).
pub const MAX_OSC52_RAW_BYTES: usize = 56_000;

/// Copy `text` to the system clipboard using the terminal's OSC 52 escape sequence.
/// Works locally and over SSH/tmux without requiring platform clipboard libraries.
pub fn copy_osc52(text: &str) -> io::Result<()> {
    if text.len() > MAX_OSC52_RAW_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!(
                "value is too large for OSC 52 clipboard ({} bytes, max {} bytes)",
                text.len(),
                MAX_OSC52_RAW_BYTES
            ),
        ));
    }
    let encoded = STANDARD.encode(text.as_bytes());
    let mut stdout = io::stdout();
    // BEL (\x07) terminator is widely supported (iTerm2, Kitty, Alacritty, WezTerm, Ghostty, tmux).
    write!(stdout, "\x1b]52;c;{encoded}\x07")?;
    stdout.flush()
}
