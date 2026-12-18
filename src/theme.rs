use ratatui::style::Color;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SyntaxTheme {
    pub key: Color,
    pub string: Color,
    pub number: Color,
    pub bool: Color,
    pub null: Color,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Theme {
    /// Primary accent — selection cursor, modal borders, mode block bg.
    pub accent: Color,
    /// Text on accent background.
    pub on: Color,
    /// Horizontal rules and subtle separators.
    pub border: Color,
    /// Opaque fill behind floating modals.
    pub panel: Color,
    /// Secondary text — column headers, hints, pagination.
    pub muted: Color,
    pub success: Color,
    pub error: Color,
    pub warn: Color,
    pub syntax: SyntaxTheme,
}

pub const THEME_NAMES: [&str; 6] = [
    "crush",
    "amber",
    "catppuccin-mocha",
    "tokyo-night",
    "nord",
    "dracula",
];

const CRUSH: Theme = Theme {
    accent: Color::Rgb(0x6B, 0x50, 0xFF),
    on: Color::Rgb(0xFF, 0xFA, 0xF1),
    border: Color::Rgb(0x3A, 0x39, 0x43),
    panel: Color::Rgb(0x26, 0x25, 0x2E),
    muted: Color::Rgb(0x85, 0x83, 0x92),
    success: Color::Rgb(0x00, 0xFF, 0xB2),
    error: Color::Rgb(0xFF, 0x57, 0x7D),
    warn: Color::Rgb(0xF5, 0xEF, 0x34),
    syntax: SyntaxTheme {
        key: Color::Rgb(0x8B, 0x75, 0xFF),
        string: Color::Rgb(0xBF, 0x97, 0x6F),
        number: Color::Rgb(0x00, 0xFF, 0xB2),
        bool: Color::Rgb(0xFF, 0x84, 0xFF),
        null: Color::Rgb(0x85, 0x83, 0x92),
    },
};

const AMBER: Theme = Theme {
    accent: Color::Rgb(0xFA, 0xB2, 0x83),
    on: Color::Black,
    border: Color::Gray,
    panel: Color::Rgb(0x1C, 0x1C, 0x1C),
    muted: Color::Gray,
    success: Color::Green,
    error: Color::Red,
    warn: Color::Yellow,
    syntax: SyntaxTheme {
        key: Color::Cyan,
        string: Color::Green,
        number: Color::Yellow,
        bool: Color::Magenta,
        null: Color::Red,
    },
};

const CATPPUCCIN_MOCHA: Theme = Theme {
    accent: Color::Rgb(0xCB, 0xA6, 0xF7),
    on: Color::Black,
    border: Color::Rgb(0x58, 0x5B, 0x70),
    panel: Color::Rgb(0x31, 0x32, 0x44),
    muted: Color::Rgb(0x6C, 0x70, 0x86),
    success: Color::Rgb(0xA6, 0xE3, 0xA1),
    error: Color::Rgb(0xF3, 0x8B, 0xA8),
    warn: Color::Rgb(0xF9, 0xE2, 0xAF),
    syntax: SyntaxTheme {
        key: Color::Rgb(0x89, 0xDC, 0xEB),
        string: Color::Rgb(0xA6, 0xE3, 0xA1),
        number: Color::Rgb(0xFA, 0xB3, 0x87),
        bool: Color::Rgb(0xCB, 0xA6, 0xF7),
        null: Color::Rgb(0xF3, 0x8B, 0xA8),
    },
};

const TOKYO_NIGHT: Theme = Theme {
    accent: Color::Rgb(0x7A, 0xA2, 0xF7),
    on: Color::Black,
    border: Color::Rgb(0x3B, 0x42, 0x61),
    panel: Color::Rgb(0x24, 0x28, 0x3B),
    muted: Color::Rgb(0x56, 0x5F, 0x89),
    success: Color::Rgb(0x9E, 0xCE, 0x6A),
    error: Color::Rgb(0xF7, 0x76, 0x8E),
    warn: Color::Rgb(0xE0, 0xAF, 0x68),
    syntax: SyntaxTheme {
        key: Color::Rgb(0x73, 0xDA, 0xCA),
        string: Color::Rgb(0x9E, 0xCE, 0x6A),
        number: Color::Rgb(0xFF, 0x9E, 0x64),
        bool: Color::Rgb(0xBB, 0x9A, 0xF7),
        null: Color::Rgb(0xF7, 0x76, 0x8E),
    },
};

const NORD: Theme = Theme {
    accent: Color::Rgb(0x88, 0xC0, 0xD0),
    on: Color::Black,
    border: Color::Rgb(0x3B, 0x42, 0x52),
    panel: Color::Rgb(0x3B, 0x42, 0x52),
    muted: Color::Rgb(0x4C, 0x56, 0x6A),
    success: Color::Rgb(0xA3, 0xBE, 0x8C),
    error: Color::Rgb(0xBF, 0x61, 0x6A),
    warn: Color::Rgb(0xEB, 0xCB, 0x8B),
    syntax: SyntaxTheme {
        key: Color::Rgb(0x81, 0xA1, 0xC1),
        string: Color::Rgb(0xA3, 0xBE, 0x8C),
        number: Color::Rgb(0xD0, 0x87, 0x70),
        bool: Color::Rgb(0xB4, 0x8E, 0xAD),
        null: Color::Rgb(0xBF, 0x61, 0x6A),
    },
};

const DRACULA: Theme = Theme {
    accent: Color::Rgb(0xBD, 0x93, 0xF9),
    on: Color::Black,
    border: Color::Rgb(0x44, 0x47, 0x5A),
    panel: Color::Rgb(0x34, 0x37, 0x46),
    muted: Color::Rgb(0x62, 0x72, 0xA4),
    success: Color::Rgb(0x50, 0xFA, 0x7B),
    error: Color::Rgb(0xFF, 0x55, 0x55),
    warn: Color::Rgb(0xF1, 0xFA, 0x8C),
    syntax: SyntaxTheme {
        key: Color::Rgb(0x8B, 0xE9, 0xFD),
        string: Color::Rgb(0xF1, 0xFA, 0x8C),
        number: Color::Rgb(0xFF, 0xB8, 0x6C),
        bool: Color::Rgb(0xBD, 0x93, 0xF9),
        null: Color::Rgb(0xFF, 0x55, 0x55),
    },
};

const NO_COLOR_THEME: Theme = Theme {
    accent: Color::Reset,
    on: Color::Reset,
    border: Color::Reset,
    panel: Color::Reset,
    muted: Color::Reset,
    success: Color::Reset,
    error: Color::Reset,
    warn: Color::Reset,
    syntax: SyntaxTheme {
        key: Color::Reset,
        string: Color::Reset,
        number: Color::Reset,
        bool: Color::Reset,
        null: Color::Reset,
    },
};

/// Whether the `NO_COLOR` environment variable is set to a non-empty value
/// (per https://no-color.org/).
pub fn no_color_enabled() -> bool {
    std::env::var("NO_COLOR").is_ok_and(|v| !v.is_empty())
}

/// Look up a built-in theme by name.
pub fn get_theme(name: &str) -> Option<Theme> {
    match name {
        "crush" => Some(CRUSH),
        "amber" => Some(AMBER),
        "catppuccin-mocha" => Some(CATPPUCCIN_MOCHA),
        "tokyo-night" => Some(TOKYO_NIGHT),
        "nord" => Some(NORD),
        "dracula" => Some(DRACULA),
        _ => None,
    }
}

/// Resolve an optional configured theme name, falling back to `"crush"`.
/// Honors `NO_COLOR` when set.
pub fn resolve_theme(name: Option<&str>) -> (&'static str, Theme) {
    let canonical = name
        .and_then(|n| THEME_NAMES.iter().position(|&t| t == n))
        .map(|idx| THEME_NAMES[idx])
        .unwrap_or("crush");
    if no_color_enabled() {
        return (canonical, NO_COLOR_THEME);
    }
    (canonical, get_theme(canonical).unwrap_or(CRUSH))
}

/// Apply a named theme in place. Returns the canonical theme name if found.
pub fn apply_theme(target: &mut Theme, name: &str) -> Option<&'static str> {
    let idx = THEME_NAMES.iter().position(|&t| t == name)?;
    let canonical = THEME_NAMES[idx];
    *target = if no_color_enabled() {
        NO_COLOR_THEME
    } else {
        get_theme(canonical)?
    };
    Some(canonical)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_themes_resolve_and_apply() {
        for name in THEME_NAMES {
            let t = get_theme(name).expect("theme should exist");
            let mut active = get_theme("crush").unwrap();
            assert_eq!(apply_theme(&mut active, name), Some(name));
            assert_eq!(active, t);
        }
        assert_eq!(get_theme("nonexistent"), None);
        assert_eq!(resolve_theme(Some("unknown")).0, "crush");
        assert_eq!(resolve_theme(None).0, "crush");
    }
}
