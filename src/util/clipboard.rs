use std::io::{self, Write};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;

/// Copy `text` to the system clipboard using the terminal's OSC 52 escape sequence.
/// Works locally and over SSH/tmux without requiring platform clipboard libraries.
pub fn copy_osc52(text: &str) -> io::Result<()> {
    let encoded = STANDARD.encode(text.as_bytes());
    let mut stdout = io::stdout();
    // BEL (\x07) terminator is widely supported (iTerm2, Kitty, Alacritty, WezTerm, Ghostty, tmux).
    write!(stdout, "\x1b]52;c;{encoded}\x07")?;
    stdout.flush()
}
