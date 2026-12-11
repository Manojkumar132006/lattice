use crossterm::event::KeyCode;
use lt_cli::tui::{App, Tab};
use lt_store::WorkspaceStore;
use ratatui::{backend::TestBackend, Terminal};
use std::fs;
use tempfile::tempdir;

#[test]
fn tui_renders_all_tabs_and_handles_navigation_and_actions() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let lt_dir = root.join(".lt");
    fs::create_dir_all(&lt_dir).unwrap();
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(
        root.join("src").join("lib.rs"),
        "pub fn greet(name: &str) -> String {\n    format!(\"hi {name}\")\n}\n",
    )
    .unwrap();

    let store = WorkspaceStore::open(&lt_dir).unwrap();
    store.create_workspace(root, "claude", Some("claude")).unwrap();

    let mut app = App::load(root);
    assert!(app.lt_initialized);
    assert_eq!(app.workspaces.len(), 1);
    assert_eq!(app.tab, Tab::Workspaces);

    let backend = TestBackend::new(100, 30);
    let mut terminal = Terminal::new(backend).unwrap();

    // Render all 4 tabs via Tab key
    for expected in [
        Tab::Workspaces,
        Tab::Skeletons,
        Tab::SemanticDiff,
        Tab::Benchmarks,
    ] {
        assert_eq!(app.tab, expected);
        terminal.draw(|f| app.draw(f)).unwrap();
        app.handle_key(KeyCode::Tab);
    }
    assert_eq!(app.tab, Tab::Workspaces);

    // Snapshot action ('s') from Workspaces tab
    app.handle_key(KeyCode::Char('s'));
    assert!(app.status_msg.contains("Snapshot 'claude'"));

    // Toggle exported-only ('e') on Skeletons tab
    app.handle_key(KeyCode::Char('2'));
    assert_eq!(app.tab, Tab::Skeletons);
    app.handle_key(KeyCode::Char('e'));
    assert!(app.exported_only);
    terminal.draw(|f| app.draw(f)).unwrap();

    // Quit ('q')
    app.handle_key(KeyCode::Char('q'));
    assert!(app.should_quit);
}
