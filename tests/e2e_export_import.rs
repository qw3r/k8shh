use std::fs;
use std::path::Path;
use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::Terminal;
use ratatui::backend::TestBackend;

use k8shh::app::App;
use k8shh::k8s::types::Entry;
use k8shh::state::store::{Action, FocusZone, Mode, reduce};

struct TempDir {
    path: std::path::PathBuf,
}

impl TempDir {
    fn new(prefix: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let pid = std::process::id();
        let path = std::env::temp_dir().join(format!("k8shh-ei-{prefix}-{pid}-{nanos}"));
        fs::create_dir_all(&path).unwrap();
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

struct Harness {
    app: App,
    terminal: Terminal<TestBackend>,
    size: (u16, u16),
}

impl Harness {
    async fn new(width: u16, height: u16) -> Self {
        let app = App::new_mock_ready().await;
        let backend = TestBackend::new(width, height);
        let terminal = Terminal::new(backend).unwrap();
        let mut h = Self {
            app,
            terminal,
            size: (width, height),
        };
        h.draw();
        h
    }

    fn draw(&mut self) {
        let app = &mut self.app;
        self.terminal.draw(|f| app.draw_frame(f)).unwrap();
    }

    fn screen(&self) -> String {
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
        self.app.send_key(key, self.size);
        self.app
            .drain_events_until_idle(Duration::from_millis(200))
            .await;
        self.draw();
    }

    async fn key(&mut self, code: KeyCode) {
        self.press(KeyEvent::new(code, KeyModifiers::NONE)).await;
    }

    async fn shift(&mut self, ch: char) {
        self.press(KeyEvent::new(KeyCode::Char(ch), KeyModifiers::SHIFT))
            .await;
    }

    async fn ctrl(&mut self, ch: char) {
        self.press(KeyEvent::new(KeyCode::Char(ch), KeyModifiers::CONTROL))
            .await;
    }

    async fn alt(&mut self, ch: char) {
        self.press(KeyEvent::new(KeyCode::Char(ch), KeyModifiers::ALT))
            .await;
    }

    async fn clear_and_type(&mut self, text: &str) {
        self.ctrl('a').await;
        self.ctrl('k').await;
        self.app.send_paste(text);
        self.draw();
    }
}

#[tokio::test]
async fn ctrl_o_and_ctrl_g_open_modals_in_both_zones_and_tab_still_toggles_focus() {
    let mut h = Harness::new(100, 30).await;
    assert_eq!(h.app.state.focus_zone, FocusZone::Toolbar);

    // Tab toggles Toolbar -> List -> Toolbar
    h.key(KeyCode::Tab).await;
    assert_eq!(h.app.state.focus_zone, FocusZone::List);
    h.key(KeyCode::Tab).await;
    assert_eq!(h.app.state.focus_zone, FocusZone::Toolbar);

    // Bare E/I, Shift+E/I, Ctrl+E/I/O/G, Alt+E/I/o/g do NOT open Export/Import modals
    h.ctrl('e').await;
    assert_eq!(h.app.state.mode, Mode::Browse);
    h.ctrl('i').await;
    assert_eq!(h.app.state.mode, Mode::Browse);
    h.ctrl('o').await;
    assert_eq!(h.app.state.mode, Mode::Browse);
    h.ctrl('g').await;
    assert_eq!(h.app.state.mode, Mode::Browse);
    h.shift('E').await;
    assert_eq!(h.app.state.mode, Mode::Browse);
    h.shift('I').await;
    assert_eq!(h.app.state.mode, Mode::Browse);
    h.key(KeyCode::Char('E')).await;
    assert_eq!(h.app.state.mode, Mode::Browse);
    h.key(KeyCode::Char('I')).await;
    assert_eq!(h.app.state.mode, Mode::Browse);
    h.alt('o').await;
    assert_eq!(h.app.state.mode, Mode::Browse);
    h.alt('g').await;
    assert_eq!(h.app.state.mode, Mode::Browse);
    h.key(KeyCode::Char('e')).await;
    assert_eq!(h.app.state.mode, Mode::Browse);
    h.key(KeyCode::Char('i')).await;
    assert_eq!(h.app.state.mode, Mode::Browse);

    // `: f e` in Toolbar opens ExportModal
    for ch in [':', 'f', 'e'] {
        h.key(KeyCode::Char(ch)).await;
    }
    assert_eq!(h.app.state.mode, Mode::ExportModal);
    assert!(h.screen().contains("EXPORT"));
    assert!(h.screen().contains("storefront.json"));
    h.key(KeyCode::Esc).await;
    assert_eq!(h.app.state.mode, Mode::Browse);

    // `: f i` in Toolbar opens ImportModal
    for ch in [':', 'f', 'i'] {
        h.key(KeyCode::Char(ch)).await;
    }
    assert_eq!(h.app.state.mode, Mode::ImportModal);
    assert!(h.screen().contains("IMPORT"));
    h.key(KeyCode::Esc).await;
    assert_eq!(h.app.state.mode, Mode::Browse);

    // Switch to List focus via Tab
    h.key(KeyCode::Tab).await;
    assert_eq!(h.app.state.focus_zone, FocusZone::List);

    // `: f e` in List opens ExportModal
    for ch in [':', 'f', 'e'] {
        h.key(KeyCode::Char(ch)).await;
    }
    assert_eq!(h.app.state.mode, Mode::ExportModal);
    h.key(KeyCode::Esc).await;

    // `: f i` in List opens ImportModal
    for ch in [':', 'f', 'i'] {
        h.key(KeyCode::Char(ch)).await;
    }
    assert_eq!(h.app.state.mode, Mode::ImportModal);
    h.key(KeyCode::Esc).await;
    assert_eq!(h.app.state.mode, Mode::Browse);
}

#[tokio::test]
async fn browse_status_bar_shows_action_menu_hint() {
    let mut h = Harness::new(180, 30).await;
    assert_eq!(h.app.state.mode, Mode::Browse);
    assert_eq!(h.app.state.focus_zone, FocusZone::Toolbar);
    assert!(h.screen().contains("[:] actions"));

    h.key(KeyCode::Tab).await;
    assert_eq!(h.app.state.focus_zone, FocusZone::List);
    assert!(h.screen().contains("[:] actions"));
}

#[tokio::test]
async fn no_secret_guards_block_export_and_import_modals() {
    let mut h = Harness::new(100, 30).await;
    reduce(&mut h.app.state, Action::ClearSecret);
    h.draw();

    for ch in [':', 'f', 'e'] {
        h.key(KeyCode::Char(ch)).await;
    }
    assert_eq!(h.app.state.mode, Mode::Browse);
    assert_eq!(
        h.app.state.status.as_ref().unwrap().text,
        "No secret loaded to export."
    );

    for ch in [':', 'f', 'i'] {
        h.key(KeyCode::Char(ch)).await;
    }
    assert_eq!(h.app.state.mode, Mode::Browse);
    assert_eq!(
        h.app.state.status.as_ref().unwrap().text,
        "No secret loaded to import into."
    );
}

#[tokio::test]
async fn export_format_toggle_swaps_extension_and_shows_binary_skip_notice() {
    let mut h = Harness::new(100, 30).await;
    h.app.state.entries.push(Entry {
        id: "bin-1".to_string(),
        key: "TLS_CERT_RAW".to_string(),
        value: "[binary: 3 bytes]".to_string(),
        original_key: None,
        binary: true,
        raw_bytes: Some(vec![0, 1, 2]),
    });

    for ch in [':', 'f', 'e'] {
        h.key(KeyCode::Char(ch)).await;
    }
    assert!(h.screen().contains("storefront.json"));
    assert!(!h.screen().contains("binary key(s) skipped"));

    // Tab toggles JSON -> .env
    h.key(KeyCode::Tab).await;
    assert!(h.screen().contains("storefront.env"));
    assert!(h.screen().contains("2 binary key(s) skipped in .env"));

    // BackTab toggles .env -> JSON
    h.key(KeyCode::BackTab).await;
    assert!(h.screen().contains("storefront.json"));

    // Down toggles JSON -> .env
    h.key(KeyCode::Down).await;
    assert!(h.screen().contains("storefront.env"));

    // Up toggles .env -> JSON
    h.key(KeyCode::Up).await;
    assert!(h.screen().contains("storefront.json"));

    // Left/Right move the cursor inside the filename and Space inserts a space
    // instead of toggling format. Move left 5 chars (before ".json") and type " v2".
    for _ in 0..5 {
        h.key(KeyCode::Left).await;
    }
    h.key(KeyCode::Char(' ')).await;
    h.key(KeyCode::Char('v')).await;
    h.key(KeyCode::Char('2')).await;
    assert!(h.screen().contains("storefront v2.json"));
    assert!(!h.screen().contains("binary key(s) skipped"));

    // Move right and insert before extension to verify Right navigation
    h.key(KeyCode::Left).await;
    h.key(KeyCode::Right).await;
    h.key(KeyCode::Char('x')).await;
    assert!(h.screen().contains("storefront v2x.json"));
}

#[tokio::test]
async fn export_overwrite_confirm_and_decline() {
    let dir = TempDir::new("overwrite");
    let target = dir.path().join("existing.json");
    fs::write(&target, "ORIGINAL").unwrap();

    let mut h = Harness::new(100, 30).await;
    for ch in [':', 'f', 'e'] {
        h.key(KeyCode::Char(ch)).await;
    }
    h.clear_and_type(target.to_str().unwrap()).await;

    // Submitting existing file shows overwrite prompt
    h.key(KeyCode::Enter).await;
    assert_eq!(h.app.state.mode, Mode::ExportModal);
    assert!(h.screen().contains("File exists. Overwrite? (y/n)"));

    // Decline with 'n' preserves original content and keeps modal open
    h.key(KeyCode::Char('n')).await;
    assert_eq!(h.app.state.mode, Mode::ExportModal);
    assert_eq!(fs::read_to_string(&target).unwrap(), "ORIGINAL");

    // Submit again and confirm with 'y' overwrites file and closes modal
    h.key(KeyCode::Enter).await;
    assert!(h.screen().contains("File exists. Overwrite? (y/n)"));
    h.key(KeyCode::Char('y')).await;
    assert_eq!(h.app.state.mode, Mode::Browse);
    let content = fs::read_to_string(&target).unwrap();
    assert!(content.contains("\"stringData\""));
    assert_ne!(content, "ORIGINAL");
    assert!(
        h.app
            .state
            .status
            .as_ref()
            .unwrap()
            .text
            .starts_with("Exported ")
    );
}

#[tokio::test]
async fn export_displays_live_git_ignore_warning_in_temp_repo() {
    let dir = TempDir::new("git");
    let status = Command::new("git")
        .args(["init", "-q"])
        .current_dir(dir.path())
        .status()
        .expect("git should be available");
    assert!(status.success());
    fs::write(dir.path().join(".gitignore"), "ignored.json\n").unwrap();

    let unignored = dir.path().join("exposed.json");
    let ignored = dir.path().join("ignored.json");

    let mut h = Harness::new(100, 30).await;
    for ch in [':', 'f', 'e'] {
        h.key(KeyCode::Char(ch)).await;
    }

    h.clear_and_type(unignored.to_str().unwrap()).await;
    assert!(
        h.screen()
            .contains("Warning: file is not ignored by git — secrets may be committed.")
    );

    h.clear_and_type(ignored.to_str().unwrap()).await;
    assert!(h.screen().contains("gitignored"));
    assert!(
        !h.screen()
            .contains("Warning: file is not ignored by git — secrets may be committed.")
    );
}

#[tokio::test]
async fn import_autocomplete_navigation_tab_complete_and_directory_descent() {
    let dir = TempDir::new("complete");
    let sub = dir.path().join("sub");
    fs::create_dir_all(&sub).unwrap();
    fs::write(sub.join("a.json"), r#"{"stringData":{"A_KEY":"1"}}"#).unwrap();
    fs::write(sub.join("b.env"), "B_KEY=2\n").unwrap();

    let mut h = Harness::new(100, 30).await;
    for ch in [':', 'f', 'i'] {
        h.key(KeyCode::Char(ch)).await;
    }
    assert_eq!(h.app.state.mode, Mode::ImportModal);

    // Typing directory path without trailing slash and pressing Enter descends into it
    h.clear_and_type(dir.path().to_str().unwrap()).await;
    h.key(KeyCode::Enter).await;
    assert_eq!(h.app.state.mode, Mode::ImportModal);
    assert!(h.screen().contains("sub/"));

    // Tab completes sub/
    h.key(KeyCode::Tab).await;
    assert_eq!(h.app.state.mode, Mode::ImportModal);
    assert!(h.screen().contains("a.json"));
    assert!(h.screen().contains("b.env"));

    // Down selects b.env, Up returns to a.json
    h.key(KeyCode::Down).await;
    h.key(KeyCode::Up).await;
    h.key(KeyCode::Tab).await;
    h.key(KeyCode::Enter).await;

    assert_eq!(h.app.state.mode, Mode::Browse);
    assert!(h.app.state.entries.iter().any(|e| e.key == "A_KEY"));
}

#[tokio::test]
async fn import_json_and_dotenv_merge_undo_redo_and_preserve_binary() {
    let dir = TempDir::new("merge");
    let json_path = dir.path().join("secret.json");
    let dotenv_path = dir.path().join("secret.env");

    let mut h = Harness::new(100, 30).await;
    // Add a binary entry so we can verify .env import preserves it
    h.app.state.entries.push(Entry {
        id: "bin-orig".to_string(),
        key: "RAW_BIN".to_string(),
        value: "[binary: 2 bytes]".to_string(),
        original_key: None,
        binary: true,
        raw_bytes: Some(vec![0, 255]),
    });
    let orig_count = h.app.state.entries.len();

    // Import JSON adding IMPORTED_JSON
    fs::write(
        &json_path,
        r#"{"stringData":{"IMPORTED_JSON":"hello-json"}}"#,
    )
    .unwrap();
    for ch in [':', 'f', 'i'] {
        h.key(KeyCode::Char(ch)).await;
    }
    h.clear_and_type(json_path.to_str().unwrap()).await;
    h.key(KeyCode::Enter).await;
    assert_eq!(h.app.state.mode, Mode::Browse);
    assert_eq!(h.app.state.entries.len(), orig_count + 1);
    assert!(
        h.app
            .state
            .entries
            .iter()
            .any(|e| e.key == "IMPORTED_JSON" && e.value == "hello-json")
    );

    // Undo and redo in one step
    h.ctrl('u').await;
    assert_eq!(h.app.state.entries.len(), orig_count);
    assert!(h.app.state.entries.iter().all(|e| e.key != "IMPORTED_JSON"));
    h.ctrl('r').await;
    assert_eq!(h.app.state.entries.len(), orig_count + 1);

    // Import .env adding IMPORTED_ENV while preserving binary RAW_BIN
    fs::write(&dotenv_path, "IMPORTED_ENV='line1\nline2'\n").unwrap();
    for ch in [':', 'f', 'i'] {
        h.key(KeyCode::Char(ch)).await;
    }
    h.clear_and_type(dotenv_path.to_str().unwrap()).await;
    h.key(KeyCode::Enter).await;
    assert_eq!(h.app.state.mode, Mode::Browse);
    assert!(
        h.app
            .state
            .entries
            .iter()
            .any(|e| e.key == "IMPORTED_ENV" && e.value == "line1\nline2")
    );
    assert!(
        h.app
            .state
            .entries
            .iter()
            .any(|e| e.key == "RAW_BIN" && e.binary && e.raw_bytes.as_deref() == Some(&[0, 255]))
    );

    // Re-importing the exact same .env is a no-op
    for ch in [':', 'f', 'i'] {
        h.key(KeyCode::Char(ch)).await;
    }
    h.clear_and_type(dotenv_path.to_str().unwrap()).await;
    h.key(KeyCode::Enter).await;
    assert_eq!(h.app.state.mode, Mode::Browse);
    assert_eq!(
        h.app.state.status.as_ref().unwrap().text,
        "Import matched current secret — no changes applied."
    );

    // Inline error on missing file stays in ImportModal
    for ch in [':', 'f', 'i'] {
        h.key(KeyCode::Char(ch)).await;
    }
    let missing = dir.path().join("does-not-exist.json");
    h.clear_and_type(missing.to_str().unwrap()).await;
    h.key(KeyCode::Enter).await;
    assert_eq!(h.app.state.mode, Mode::ImportModal);
    assert!(h.screen().contains("I/O error:"));
}

#[test]
fn non_tty_exits_1_and_unknown_export_import_subcommands_rejected() {
    let bin = env!("CARGO_BIN_EXE_k8shh");

    let bare = Command::new(bin).output().expect("failed to run k8shh");
    assert_eq!(bare.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&bare.stderr)
            .contains("k8shh requires an interactive terminal (TTY).")
    );

    for sub in ["export", "import"] {
        let out = Command::new(bin)
            .arg(sub)
            .output()
            .expect("failed to run k8shh");
        assert!(
            !out.status.success(),
            "k8shh {sub} should be rejected by clap"
        );
    }
}
