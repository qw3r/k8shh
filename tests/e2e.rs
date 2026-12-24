use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseEvent, MouseEventKind};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use serde::{Deserialize, Serialize};

use k8shh::app::App;
use k8shh::k8s::secrets::is_dirty;
use k8shh::state::store::{FocusZone, ModalSub, Mode, TOOLBAR_CONTROLS};
use k8shh::util::mask::MaskMode;

#[derive(Debug, Clone, Serialize, Deserialize)]
enum RecordedStep {
    Key {
        code: String,
        ctrl: bool,
        alt: bool,
        shift: bool,
    },
    Paste(String),
    MouseScroll(i8),
    Resize(u16, u16),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct RecordedSession {
    seed: u64,
    initial_size: (u16, u16),
    steps: Vec<RecordedStep>,
    failure: Option<String>,
}

impl RecordedStep {
    fn from_key(key: KeyEvent) -> Self {
        let code = match key.code {
            KeyCode::Char(c) => format!("Char:{c}"),
            KeyCode::Enter => "Enter".to_string(),
            KeyCode::Esc => "Esc".to_string(),
            KeyCode::Tab => "Tab".to_string(),
            KeyCode::Backspace => "Backspace".to_string(),
            KeyCode::Delete => "Delete".to_string(),
            KeyCode::Up => "Up".to_string(),
            KeyCode::Down => "Down".to_string(),
            KeyCode::Left => "Left".to_string(),
            KeyCode::Right => "Right".to_string(),
            KeyCode::Home => "Home".to_string(),
            KeyCode::End => "End".to_string(),
            KeyCode::PageUp => "PageUp".to_string(),
            KeyCode::PageDown => "PageDown".to_string(),
            other => format!("{other:?}"),
        };
        Self::Key {
            code,
            ctrl: key.modifiers.contains(KeyModifiers::CONTROL),
            alt: key.modifiers.contains(KeyModifiers::ALT),
            shift: key.modifiers.contains(KeyModifiers::SHIFT),
        }
    }

    fn to_key_event(&self) -> Option<KeyEvent> {
        let Self::Key {
            code,
            ctrl,
            alt,
            shift,
        } = self
        else {
            return None;
        };
        let mut mods = KeyModifiers::NONE;
        if *ctrl {
            mods |= KeyModifiers::CONTROL;
        }
        if *alt {
            mods |= KeyModifiers::ALT;
        }
        if *shift {
            mods |= KeyModifiers::SHIFT;
        }
        let kc = if let Some(rest) = code.strip_prefix("Char:") {
            KeyCode::Char(rest.chars().next()?)
        } else {
            match code.as_str() {
                "Enter" => KeyCode::Enter,
                "Esc" => KeyCode::Esc,
                "Tab" => KeyCode::Tab,
                "Backspace" => KeyCode::Backspace,
                "Delete" => KeyCode::Delete,
                "Up" => KeyCode::Up,
                "Down" => KeyCode::Down,
                "Left" => KeyCode::Left,
                "Right" => KeyCode::Right,
                "Home" => KeyCode::Home,
                "End" => KeyCode::End,
                "PageUp" => KeyCode::PageUp,
                "PageDown" => KeyCode::PageDown,
                _ => return None,
            }
        };
        Some(KeyEvent::new(kc, mods))
    }
}

struct TestHarness {
    app: App,
    terminal: Terminal<TestBackend>,
    size: (u16, u16),
    steps: Vec<RecordedStep>,
}

impl TestHarness {
    async fn new(width: u16, height: u16) -> Self {
        let app = App::new_mock_ready().await;
        let backend = TestBackend::new(width, height);
        let terminal = Terminal::new(backend).unwrap();
        let mut h = Self {
            app,
            terminal,
            size: (width, height),
            steps: Vec::new(),
        };
        h.draw();
        h
    }

    fn draw(&mut self) {
        let app = &mut self.app;
        self.terminal.draw(|f| app.draw_frame(f)).unwrap();
    }

    fn screen_text(&self) -> String {
        let buf = self.terminal.backend().buffer();
        let mut out = String::new();
        for y in 0..buf.area.height {
            for x in 0..buf.area.width {
                out.push_str(buf[(x, y)].symbol());
            }
            out.push('\n');
        }
        out
    }

    async fn press(&mut self, key: KeyEvent) {
        self.steps.push(RecordedStep::from_key(key));
        self.app.send_key(key, self.size);
        self.app
            .drain_events_until_idle(Duration::from_millis(200))
            .await;
        self.draw();
    }

    async fn key(&mut self, code: KeyCode) {
        self.press(KeyEvent::new(code, KeyModifiers::NONE)).await;
    }

    async fn ctrl(&mut self, ch: char) {
        self.press(KeyEvent::new(KeyCode::Char(ch), KeyModifiers::CONTROL))
            .await;
    }

    async fn alt(&mut self, ch: char) {
        self.press(KeyEvent::new(KeyCode::Char(ch), KeyModifiers::ALT))
            .await;
    }

    async fn alt_shift(&mut self, ch: char) {
        self.press(KeyEvent::new(
            KeyCode::Char(ch),
            KeyModifiers::ALT | KeyModifiers::SHIFT,
        ))
        .await;
    }

    async fn shift_enter(&mut self) {
        self.press(KeyEvent::new(KeyCode::Enter, KeyModifiers::SHIFT))
            .await;
    }

    async fn type_str(&mut self, s: &str) {
        for ch in s.chars() {
            self.key(KeyCode::Char(ch)).await;
        }
    }

    async fn paste(&mut self, s: &str) {
        self.steps.push(RecordedStep::Paste(s.to_string()));
        self.app.send_paste(s);
        self.draw();
    }

    async fn scroll(&mut self, delta: i8) {
        self.steps.push(RecordedStep::MouseScroll(delta));
        let kind = if delta < 0 {
            MouseEventKind::ScrollUp
        } else {
            MouseEventKind::ScrollDown
        };
        self.app.send_mouse(MouseEvent {
            kind,
            column: 10,
            row: 10,
            modifiers: KeyModifiers::NONE,
        });
        self.draw();
    }

    fn resize(&mut self, width: u16, height: u16) {
        self.steps.push(RecordedStep::Resize(width, height));
        self.size = (width, height);
        self.terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
        self.draw();
    }

    async fn select_entry(&mut self, key_name: &str) {
        if self.app.state.focus_zone != FocusZone::List {
            self.key(KeyCode::Tab).await;
        }
        let target = self
            .app
            .state
            .entries
            .iter()
            .position(|e| e.key == key_name)
            .unwrap_or_else(|| panic!("entry {key_name:?} not found"));
        self.key(KeyCode::Home).await;
        for _ in 0..target {
            self.key(KeyCode::Down).await;
        }
    }

    fn check_invariants(&self) -> Result<(), String> {
        let st = &self.app.state;
        if st.toolbar_index >= TOOLBAR_CONTROLS.len() {
            return Err(format!("toolbar_index {} out of bounds", st.toolbar_index));
        }
        if !st.entries.is_empty() && st.selected_index >= st.entries.len() {
            return Err(format!(
                "selected_index {} >= entries.len() {}",
                st.selected_index,
                st.entries.len()
            ));
        }
        match &st.mode {
            Mode::EditName { entry_id }
            | Mode::EditValue { entry_id }
            | Mode::ValueModal { entry_id, .. }
            | Mode::KeyDiff { entry_id }
                if !st.entries.iter().any(|e| e.id == *entry_id) =>
            {
                return Err(format!(
                    "mode {:?} references missing entry_id {entry_id}",
                    st.mode
                ));
            }
            _ => {}
        }
        Ok(())
    }

    async fn replay_step(&mut self, step: &RecordedStep) {
        match step {
            RecordedStep::Key { .. } => {
                if let Some(ev) = step.to_key_event() {
                    self.press(ev).await;
                }
            }
            RecordedStep::Paste(s) => self.paste(s).await,
            RecordedStep::MouseScroll(d) => self.scroll(*d).await,
            RecordedStep::Resize(w, h) => self.resize(*w, *h),
        }
    }
}

#[tokio::test]
async fn e2e_startup_smart_masking_and_search() {
    let mut h = TestHarness::new(120, 32).await;
    let screen = h.screen_text();
    assert!(screen.contains("MOCK"));
    assert!(screen.contains("HIDE: smart"));
    assert!(screen.contains("storefront"));
    // Smart masking hides API_KEY value, DB password, and Escher secret, while keeping plain config & FLIPPER_* visible.
    assert!(screen.contains("staging"));
    assert!(screen.contains("postgres://app:••••@db.example.test:5432/appdb"));
    assert!(!screen.contains("ak_mock_9f8e7d6c5b4a"));
    assert!(!screen.contains("escher_super_secret_key"));
    assert!(screen.contains("billing_storefront_v1"));
    assert!(screen.contains("*,-1042,-2088"));
    assert!(screen.contains("[bin]"));

    // Option+H rotates Smart -> Reveal -> HideAll -> Smart
    h.alt('h').await;
    assert_eq!(h.app.state.mask_mode, MaskMode::Reveal);
    let revealed = h.screen_text();
    assert!(revealed.contains("REVEALED"));
    assert!(revealed.contains("ak_mock_9f8e7d6c5b4a"));

    h.alt('h').await;
    assert_eq!(h.app.state.mask_mode, MaskMode::HideAll);
    let hidden = h.screen_text();
    assert!(hidden.contains("HIDE: all"));
    assert!(!hidden.contains("= staging"));
    assert!(!hidden.contains("postgres://"));

    h.alt('h').await;
    assert_eq!(h.app.state.mask_mode, MaskMode::Smart);

    // '/' filters rows and Esc clears
    h.key(KeyCode::Char('/')).await;
    h.type_str("LOG_LEVEL").await;
    h.key(KeyCode::Enter).await;
    let filtered = h.screen_text();
    assert!(filtered.contains("LOG_LEVEL"));
    assert!(filtered.contains("1/10"));
    h.key(KeyCode::Esc).await;
    assert!(h.app.state.filter.is_empty());
}

#[tokio::test]
async fn e2e_json_edit_validation_option_f_and_key_diff() {
    let mut h = TestHarness::new(120, 32).await;
    h.select_entry("FEATURE_FLAGS").await;

    // Enter on JSON opens formatted ValueModal directly in Edit mode
    h.key(KeyCode::Enter).await;
    assert!(matches!(
        h.app.state.mode,
        Mode::ValueModal {
            sub: ModalSub::Edit,
            ..
        }
    ));
    let modal = h.screen_text();
    assert!(modal.contains("JSON · EDIT"));
    assert!(modal.contains("\"darkMode\": true"));

    // Corrupt JSON by deleting closing '}' -> Esc prompts confirm-with-diff;
    // pressing Keep ('y') validates JSON, shows error, and stays in Edit mode.
    h.key(KeyCode::Backspace).await;
    h.key(KeyCode::Esc).await;
    assert!(matches!(h.app.state.mode, Mode::ConfirmEditExit { .. }));
    let confirm = h.screen_text();
    assert!(confirm.contains("Keep changes?"));
    h.key(KeyCode::Char('y')).await;
    assert!(matches!(
        h.app.state.mode,
        Mode::ValueModal {
            sub: ModalSub::Edit,
            ..
        }
    ));
    assert!(h.screen_text().contains("Invalid JSON"));

    // Fix JSON by typing '}' -> error clears, Option+F compacts, Option+F formats
    h.key(KeyCode::Char('}')).await;
    assert!(!h.screen_text().contains("Invalid JSON"));
    h.alt('f').await;
    assert!(h.screen_text().contains("\"darkMode\":true"));
    h.alt('f').await;
    assert!(h.screen_text().contains("\"darkMode\": true"));

    // Edit a value in JSON (replace true with false via paste after selecting a simple change)
    // Actually let's toggle darkMode: first move to line with darkMode or simply edit LOG_LEVEL too.
    // Esc from Edit (opened from list) returns directly to Browse and commits compacted JSON.
    h.key(KeyCode::Esc).await;
    assert_eq!(h.app.state.mode, Mode::Browse);

    // Edit LOG_LEVEL inline, then press Alt+d to view key diff modal
    h.select_entry("LOG_LEVEL").await;
    h.key(KeyCode::Enter).await;
    h.ctrl('w').await; // delete "warn"
    h.type_str("debug").await;
    h.key(KeyCode::Enter).await;
    assert_eq!(h.app.state.mode, Mode::Browse);

    // Bare 'd' opens key diff modal directly
    h.key(KeyCode::Char('d')).await;
    assert!(matches!(h.app.state.mode, Mode::KeyDiff { .. }));
    let diff_screen = h.screen_text();
    assert!(diff_screen.contains("Diff · LOG_LEVEL"));
    assert!(diff_screen.contains("- warn"));
    assert!(diff_screen.contains("+ debug"));

    h.key(KeyCode::Esc).await;
    assert_eq!(h.app.state.mode, Mode::Browse);
}

#[tokio::test]
async fn e2e_view_mode_origin_aware_esc() {
    let mut h = TestHarness::new(120, 32).await;
    h.select_entry("FEATURE_FLAGS").await;

    // Safe lowercase 'v' opens ValueModal in View mode
    h.key(KeyCode::Char('v')).await;
    assert!(matches!(
        h.app.state.mode,
        Mode::ValueModal {
            sub: ModalSub::View,
            ..
        }
    ));

    // 'e' enters Edit mode; Esc returns back to View mode (not the list!)
    h.key(KeyCode::Char('e')).await;
    assert!(matches!(
        h.app.state.mode,
        Mode::ValueModal {
            sub: ModalSub::Edit,
            ..
        }
    ));
    h.key(KeyCode::Esc).await;
    assert!(matches!(
        h.app.state.mode,
        Mode::ValueModal {
            sub: ModalSub::View,
            ..
        }
    ));

    // Esc from View mode returns to the list
    h.key(KeyCode::Esc).await;
    assert_eq!(h.app.state.mode, Mode::Browse);
}

#[tokio::test]
async fn e2e_add_shift_enter_delete_undo_redo_and_save_creates_backup() {
    let mut h = TestHarness::new(120, 32).await;
    let initial_len = h.app.state.entries.len();

    // Add a new entry ('a')
    h.key(KeyCode::Tab).await;
    h.key(KeyCode::Char('a')).await;
    h.type_str("NEW_KEY").await;
    h.key(KeyCode::Enter).await;
    assert_eq!(h.app.state.entries.len(), initial_len + 1);

    // Shift+Enter edits the key name
    h.select_entry("NEW_KEY").await;
    h.shift_enter().await;
    assert!(matches!(h.app.state.mode, Mode::EditName { .. }));
    h.type_str("_2").await;
    h.key(KeyCode::Enter).await;
    assert!(h.app.state.entries.iter().any(|e| e.key == "NEW_KEY_2"));

    // Delete deletes it
    h.select_entry("NEW_KEY_2").await;
    h.key(KeyCode::Delete).await;
    assert_eq!(h.app.state.entries.len(), initial_len);

    // Ctrl+U restores deleted key, Ctrl+R deletes again, Ctrl+U restores again
    h.ctrl('u').await;
    assert!(h.app.state.entries.iter().any(|e| e.key == "NEW_KEY_2"));
    h.ctrl('r').await;
    assert_eq!(h.app.state.entries.len(), initial_len);
    h.ctrl('u').await;
    assert!(h.app.state.entries.iter().any(|e| e.key == "NEW_KEY_2"));

    // Save to mock cluster (turn off restart to keep test fast, then confirm with 'y')
    h.ctrl('s').await;
    assert_eq!(h.app.state.mode, Mode::ConfirmSave);
    h.key(KeyCode::Char(' ')).await; // toggle restart off
    h.key(KeyCode::Char('y')).await;
    assert_eq!(h.app.state.mode, Mode::Browse);

    // Opening overall backups via `: b a` should now show 6 snapshots (5 initial + 1 auto-created on save!)
    for ch in [':', 'b', 'a'] {
        h.key(KeyCode::Char(ch)).await;
    }
    assert_eq!(h.app.state.mode, Mode::BackupModal);
    assert!(h.screen_text().contains("6 snapshots"));
}

#[tokio::test]
async fn e2e_backups_key_scoped_overall_diff_search_and_restore() {
    let mut h = TestHarness::new(120, 32).await;
    h.select_entry("LOG_LEVEL").await;

    // Lowercase 'b' opens key-scoped backup history for LOG_LEVEL
    h.key(KeyCode::Char('b')).await;
    assert_eq!(h.app.state.mode, Mode::BackupModal);
    assert!(h.screen_text().contains("Backups: storefront/LOG_LEVEL"));

    // Bare 'B' inside modal must NOT switch to overall backups (ESC [ B trap)
    h.key(KeyCode::Char('B')).await;
    assert!(h.screen_text().contains("Backups: storefront/LOG_LEVEL"));

    // Alt+Shift+B inside modal switches to overall backups
    h.alt_shift('B').await;
    assert!(h.screen_text().contains("Backups: storefront-backup"));
    assert!(h.screen_text().contains("Diff vs Prev"));

    // '/' searches for deleted value "tok_legacy"
    h.key(KeyCode::Char('/')).await;
    h.type_str("tok_legacy").await;
    h.key(KeyCode::Enter).await;
    let filtered = h.screen_text();
    assert!(filtered.contains("LEGACY_TOKEN"));
    assert!(filtered.contains("2/5"));

    // Esc clears search, 'R' stages whole-secret restore into working copy
    h.key(KeyCode::Esc).await;
    h.key(KeyCode::Down).await;
    h.key(KeyCode::Char('R')).await;
    assert_eq!(h.app.state.mode, Mode::Browse);
    assert!(h.screen_text().contains("● unsaved"));

    // `: s x` prompts discard, 'y' resets cleanly
    for ch in [':', 's', 'x'] {
        h.key(KeyCode::Char(ch)).await;
    }
    assert!(matches!(h.app.state.mode, Mode::ConfirmDiscard { .. }));
    h.key(KeyCode::Char('y')).await;
    assert!(h.screen_text().contains("○ clean"));
}

#[tokio::test]
async fn e2e_help_modal_no_scroll_overshoot_and_ctrl_q_only() {
    let mut h = TestHarness::new(80, 20).await;

    // Open help modal and overshoot Down 60 times
    h.key(KeyCode::Char('?')).await;
    assert_eq!(h.app.state.mode, Mode::Help);
    for _ in 0..60 {
        h.key(KeyCode::Down).await;
    }
    let bottom = h.app.help_scroll();
    assert!(bottom > 0);

    // Single Up immediately scrolls up by 1 (no accumulated overshoot!)
    h.key(KeyCode::Up).await;
    assert_eq!(h.app.help_scroll(), bottom - 1);
    h.key(KeyCode::Esc).await;
    assert_eq!(h.app.state.mode, Mode::Browse);

    // Plain 'q' does NOT quit
    h.key(KeyCode::Char('q')).await;
    assert!(!h.app.should_quit());

    // Make an edit, then Ctrl+Q prompts Discard unsaved changes
    h.select_entry("LOG_LEVEL").await;
    h.key(KeyCode::Delete).await;
    h.ctrl('q').await;
    assert!(matches!(h.app.state.mode, Mode::ConfirmDiscard { .. }));
    assert!(!h.app.should_quit());

    // Second Ctrl+Q confirms quit
    h.ctrl('q').await;
    assert!(h.app.should_quit());
}

struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed.max(1))
    }
    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn range(&mut self, n: usize) -> usize {
        (self.next_u64() as usize) % n
    }
}

fn random_step(rng: &mut Rng) -> RecordedStep {
    match rng.range(24) {
        0 => RecordedStep::from_key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE)),
        1 => RecordedStep::from_key(KeyEvent::new(KeyCode::Up, KeyModifiers::NONE)),
        2 => RecordedStep::from_key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE)),
        3 => RecordedStep::from_key(KeyEvent::new(KeyCode::Left, KeyModifiers::NONE)),
        4 => RecordedStep::from_key(KeyEvent::new(KeyCode::Right, KeyModifiers::NONE)),
        5 => RecordedStep::from_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE)),
        6 => RecordedStep::from_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::SHIFT)),
        7 => RecordedStep::from_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE)),
        8 => RecordedStep::from_key(KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE)),
        9 => RecordedStep::from_key(KeyEvent::new(KeyCode::Delete, KeyModifiers::NONE)),
        10 => RecordedStep::from_key(KeyEvent::new(KeyCode::PageDown, KeyModifiers::NONE)),
        11 => RecordedStep::from_key(KeyEvent::new(KeyCode::PageUp, KeyModifiers::NONE)),
        12 => RecordedStep::from_key(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL)),
        13 => RecordedStep::from_key(KeyEvent::new(KeyCode::Char('r'), KeyModifiers::CONTROL)),
        14 => RecordedStep::from_key(KeyEvent::new(KeyCode::Char('d'), KeyModifiers::CONTROL)),
        15 => RecordedStep::from_key(KeyEvent::new(KeyCode::Char('h'), KeyModifiers::ALT)),
        16 => RecordedStep::from_key(KeyEvent::new(KeyCode::Char('f'), KeyModifiers::ALT)),
        17 => {
            const KEYS: &[char] = &[
                'a', 'b', 'B', 'd', 'e', 'j', 'k', 'n', 'r', 'R', 's', 't', 'T', 'v', 'x', '/',
                '?', '[', ']', ' ', '日', '🔑', '{', '}', '"',
            ];
            let c = KEYS[rng.range(KEYS.len())];
            RecordedStep::from_key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE))
        }
        18 => {
            const PASTES: &[&str] = &[
                "hello world",
                r#"{"k":"v","n":1}"#,
                "{broken json",
                "line1\nline2\r\nline3",
                "日本語テスト🔑",
                "postgres://u:p@host:5432/db",
            ];
            RecordedStep::Paste(PASTES[rng.range(PASTES.len())].to_string())
        }
        19 => RecordedStep::MouseScroll(if rng.range(2) == 0 { -1 } else { 1 }),
        20 => {
            const SIZES: &[(u16, u16)] = &[(15, 5), (40, 10), (80, 24), (120, 36), (140, 42)];
            let (w, h) = SIZES[rng.range(SIZES.len())];
            RecordedStep::Resize(w, h)
        }
        21 => RecordedStep::from_key(KeyEvent::new(KeyCode::Home, KeyModifiers::NONE)),
        22 => RecordedStep::from_key(KeyEvent::new(KeyCode::End, KeyModifiers::NONE)),
        _ => RecordedStep::from_key(KeyEvent::new(KeyCode::Char('w'), KeyModifiers::CONTROL)),
    }
}

fn save_failure_recording(session: &RecordedSession) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("recordings");
    let _ = fs::create_dir_all(&dir);
    let path = dir.join(format!("failure_{}.json", session.seed));
    let _ = fs::write(&path, serde_json::to_string_pretty(session).unwrap());
    path
}

#[tokio::test]
async fn e2e_random_fuzz_invariants_with_recording() {
    let seeds: Vec<u64> = if let Ok(s) = std::env::var("K8SHH_FUZZ_SEED")
        && let Ok(parsed) = s.parse::<u64>()
    {
        vec![parsed]
    } else {
        (1..=20u64)
            .map(|i| i.wrapping_mul(0x9E37_79B9_7F4A_7C15))
            .collect()
    };

    for seed in seeds {
        let mut rng = Rng::new(seed);
        let mut h = TestHarness::new(100, 28).await;

        for step_idx in 0..150 {
            let step = random_step(&mut rng);
            h.replay_step(&step).await;
            if let Err(err) = h.check_invariants() {
                let session = RecordedSession {
                    seed,
                    initial_size: (100, 28),
                    steps: h.steps.clone(),
                    failure: Some(format!("step {step_idx}: {err}")),
                };
                let saved = save_failure_recording(&session);
                panic!(
                    "Fuzz invariant failed on seed {seed} step {step_idx}: {err}\nSaved recording to {}",
                    saved.display()
                );
            }
        }
    }
}

#[tokio::test]
async fn property_noop_edit_never_marks_entry_dirty() {
    let h_init = TestHarness::new(120, 32).await;
    let keys: Vec<String> = h_init
        .app
        .state
        .entries
        .iter()
        .map(|e| e.key.clone())
        .collect();

    for key_name in keys {
        // 1. Direct Enter -> Esc (no edits) must never dirty the secret or mutate the value.
        let mut h = TestHarness::new(120, 32).await;
        h.select_entry(&key_name).await;
        let before = h.app.state.entries.clone();
        assert!(!is_dirty(&h.app.state.original, &h.app.state.entries));

        h.key(KeyCode::Enter).await;
        h.key(KeyCode::Esc).await;

        if is_dirty(&h.app.state.original, &h.app.state.entries) || h.app.state.entries != before {
            let session = RecordedSession {
                seed: 0,
                initial_size: (120, 32),
                steps: h.steps.clone(),
                failure: Some(format!(
                    "No-op Enter->Esc on key \"{key_name}\" dirtied secret (before={:?}, after={:?})",
                    before.iter().find(|e| e.key == key_name).map(|e| &e.value),
                    h.app
                        .state
                        .entries
                        .iter()
                        .find(|e| e.key == key_name)
                        .map(|e| &e.value),
                )),
            };
            let saved = save_failure_recording(&session);
            panic!(
                "Property violated: opening \"{key_name}\" with Enter and closing with Esc without edits marked it changed!\nSaved recording to {}",
                saved.display()
            );
        }

        // 2. View (Ctrl+V) -> Edit (e) -> Esc (View) -> Enter (Commit) with no edits must also stay clean.
        let mut h2 = TestHarness::new(120, 32).await;
        h2.select_entry(&key_name).await;
        let before2 = h2.app.state.entries.clone();

        h2.ctrl('v').await;
        h2.key(KeyCode::Char('e')).await;
        h2.key(KeyCode::Esc).await;
        h2.key(KeyCode::Enter).await;

        if is_dirty(&h2.app.state.original, &h2.app.state.entries)
            || h2.app.state.entries != before2
        {
            let session = RecordedSession {
                seed: 1,
                initial_size: (120, 32),
                steps: h2.steps.clone(),
                failure: Some(format!(
                    "No-op v->e->Esc->Enter on key \"{key_name}\" dirtied secret"
                )),
            };
            let saved = save_failure_recording(&session);
            panic!(
                "Property violated: v->e->Esc->Enter on \"{key_name}\" without edits marked it changed!\nSaved recording to {}",
                saved.display()
            );
        }
    }
}

#[tokio::test]
async fn property_edit_then_undo_in_modal_stays_clean() {
    let h_init = TestHarness::new(120, 32).await;
    let keys: Vec<String> = h_init
        .app
        .state
        .entries
        .iter()
        .filter(|e| !e.binary)
        .map(|e| e.key.clone())
        .collect();

    for key_name in keys {
        let mut h = TestHarness::new(120, 32).await;
        h.select_entry(&key_name).await;
        h.key(KeyCode::Enter).await;
        h.key(KeyCode::Char('x')).await;
        h.ctrl('u').await; // undo the typed 'x'
        h.key(KeyCode::Esc).await;

        assert!(
            !is_dirty(&h.app.state.original, &h.app.state.entries),
            "Property violated: typing 'x' then Ctrl+U (undo) then Esc on \"{key_name}\" left secret dirty!"
        );
    }
}

#[tokio::test]
async fn e2e_bare_keys_do_not_trigger_browse_actions() {
    let mut h = TestHarness::new(120, 32).await;
    h.key(KeyCode::Tab).await; // List focus
    assert_eq!(h.app.state.focus_zone, FocusZone::List);
    let initial_entries = h.app.state.entries.len();
    let initial_cols = h.app.state.name_column_offset;

    for bare in [
        'B', 'H', '[', ']', 'E', 'I', 'T', 't', 's', 'r', 'x', '<', '>',
    ] {
        h.key(KeyCode::Char(bare)).await;
        assert_eq!(
            h.app.state.mode,
            Mode::Browse,
            "bare '{bare}' must stay in Browse mode"
        );
        assert_eq!(h.app.state.mask_mode, MaskMode::Smart);
        assert_eq!(h.app.state.entries.len(), initial_entries);
        assert_eq!(h.app.state.name_column_offset, initial_cols);
    }

    // `: b a` opens overall backups
    for ch in [':', 'b', 'a'] {
        h.key(KeyCode::Char(ch)).await;
    }
    assert_eq!(h.app.state.mode, Mode::BackupModal);
    assert!(h.screen_text().contains("Backups: storefront-backup"));
    h.key(KeyCode::Esc).await;
    assert_eq!(h.app.state.mode, Mode::Browse);

    // `: v r` enters Resize mode; Left/Right/h/l resize; Enter exits
    for ch in [':', 'v', 'r'] {
        h.key(KeyCode::Char(ch)).await;
    }
    assert_eq!(h.app.state.mode, Mode::Resize);
    h.key(KeyCode::Right).await;
    assert_eq!(h.app.state.name_column_offset, initial_cols + 1);
    h.key(KeyCode::Char('h')).await;
    assert_eq!(h.app.state.name_column_offset, initial_cols);
    h.key(KeyCode::Esc).await;
    assert_eq!(h.app.state.mode, Mode::Browse);
}

#[tokio::test]
async fn e2e_replay_recorded_regressions() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("recordings");
    let Ok(entries) = fs::read_dir(&dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let raw = fs::read_to_string(&path).expect("read recording");
        let session: RecordedSession = serde_json::from_str(&raw).expect("parse recording");
        let (w, h_rows) = session.initial_size;
        let mut h = TestHarness::new(w, h_rows).await;
        for (idx, step) in session.steps.iter().enumerate() {
            h.replay_step(step).await;
            if let Err(err) = h.check_invariants() {
                panic!("Replay of {} failed at step {idx}: {err}", path.display());
            }
        }
    }
}

#[tokio::test]
async fn e2e_diff_views_show_unmasked_values_regardless_of_mask_mode() {
    // Test both Smart and HideAll mask modes independently.
    for target_mode in [MaskMode::Smart, MaskMode::HideAll] {
        let mut h = TestHarness::new(120, 32).await;
        while h.app.state.mask_mode != target_mode {
            h.alt('h').await;
        }
        h.select_entry("API_KEY").await;
        let orig_val = h
            .app
            .state
            .entries
            .iter()
            .find(|e| e.key == "API_KEY")
            .unwrap()
            .value
            .clone();

        // Browse list stays masked.
        let browse = h.screen_text();
        assert!(
            !browse.contains(&orig_val),
            "Browse list must keep API_KEY masked in {target_mode:?}"
        );

        // Edit API_KEY and press Esc -> edit_confirm_modal shows unmasked diff.
        h.key(KeyCode::Enter).await;
        h.type_str("_NEW").await;
        h.key(KeyCode::Esc).await;
        assert!(matches!(h.app.state.mode, Mode::ConfirmEditExit { .. }));
        let confirm = h.screen_text();
        assert!(confirm.contains(&format!("- {orig_val}")));
        assert!(confirm.contains(&format!("+ {orig_val}_NEW")));

        // Keep the change.
        h.key(KeyCode::Char('y')).await;
        assert_eq!(h.app.state.mode, Mode::Browse);

        // 'd' -> key_diff_modal shows unmasked diff.
        h.key(KeyCode::Char('d')).await;
        assert!(matches!(h.app.state.mode, Mode::KeyDiff { .. }));
        let key_diff = h.screen_text();
        assert!(key_diff.contains(&format!("- {orig_val}")));
        assert!(key_diff.contains(&format!("+ {orig_val}_NEW")));
        h.key(KeyCode::Esc).await;

        // Ctrl+S -> diff_confirm_modal shows unmasked diff.
        h.ctrl('s').await;
        assert_eq!(h.app.state.mode, Mode::ConfirmSave);
        let save_diff = h.screen_text();
        assert!(save_diff.contains(&format!("- {orig_val}")));
        assert!(save_diff.contains(&format!("+ {orig_val}_NEW")));
        h.key(KeyCode::Esc).await;

        // Backup modal ('b') on DATABASE_URL shows unmasked password values even in Smart/HideAll.
        h.select_entry("DATABASE_URL").await;
        h.key(KeyCode::Char('b')).await;
        assert_eq!(h.app.state.mode, Mode::BackupModal);
        let backup_screen = h.screen_text();
        assert!(
            backup_screen.contains("postgres://app:s3cr3t@db.example.test:5432/appdb"),
            "backup modal should show unmasked password in {target_mode:?}:\n{backup_screen}"
        );
        assert!(
            backup_screen.contains("postgres://app:oldpass@db.example.test:5432/appdb"),
            "backup modal should show unmasked previous password in {target_mode:?}"
        );
        h.key(KeyCode::Esc).await;
    }
}
