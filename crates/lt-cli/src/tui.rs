use crate::bench::{collect_source_files, compute_bench_report, BenchReport};
use crossterm::{
    event::{self, Event, KeyCode, KeyEventKind},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use lt_ast::{detect_language, semantic_diff_file, AstEngine};
use lt_core::{
    AgentWorkspace, DiffKind, ObjectHash, Operation, OperationKind, SemVerImpact, SymbolDiff,
};
use lt_mcp::telemetry::{count_bpe_tokens, MetricEvent};
use lt_sandbox::{verify_workspace, LocalCowBackend};
use lt_store::WorkspaceStore;
use ratatui::{
    backend::CrosstermBackend,
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, BorderType, Borders, List, ListItem, Paragraph, Tabs, Wrap},
    Frame, Terminal,
};
use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Workspaces = 0,
    Skeletons = 1,
    SemanticDiff = 2,
    Benchmarks = 3,
}

impl Tab {
    const ALL: [Tab; 4] = [
        Tab::Workspaces,
        Tab::Skeletons,
        Tab::SemanticDiff,
        Tab::Benchmarks,
    ];

    fn title(self) -> &'static str {
        match self {
            Tab::Workspaces => "1 Workspaces",
            Tab::Skeletons => "2 Skeletons",
            Tab::SemanticDiff => "3 Semantic Diff",
            Tab::Benchmarks => "4 Benchmarks & MCP",
        }
    }

    fn next(self) -> Self {
        match self {
            Tab::Workspaces => Tab::Skeletons,
            Tab::Skeletons => Tab::SemanticDiff,
            Tab::SemanticDiff => Tab::Benchmarks,
            Tab::Benchmarks => Tab::Workspaces,
        }
    }

    fn prev(self) -> Self {
        match self {
            Tab::Workspaces => Tab::Benchmarks,
            Tab::Skeletons => Tab::Workspaces,
            Tab::SemanticDiff => Tab::Skeletons,
            Tab::Benchmarks => Tab::SemanticDiff,
        }
    }
}

#[derive(Debug, Clone)]
pub struct SkeletonPreview {
    pub rel_path: String,
    pub raw_tokens: usize,
    pub skeleton_tokens: usize,
    pub symbol_count: usize,
    pub code: String,
}

#[derive(Debug, Clone, Default)]
pub struct McpMetricsSummary {
    pub total_calls: usize,
    pub total_raw: usize,
    pub total_served: usize,
    pub by_tool: Vec<(String, usize, usize, usize)>,
}

/// Elm/Bubble-Tea-style application state for `lt ui`.
pub struct App {
    pub root: PathBuf,
    pub lt_initialized: bool,
    pub tab: Tab,
    pub should_quit: bool,
    pub status_msg: String,

    // Workspaces tab
    pub workspaces: Vec<AgentWorkspace>,
    pub ws_idx: usize,
    pub ws_history: Vec<(ObjectHash, Operation)>,

    // Skeletons tab
    pub files: Vec<PathBuf>,
    pub file_idx: usize,
    pub exported_only: bool,
    pub skeleton_preview: Option<SkeletonPreview>,
    pub skeleton_scroll: u16,

    // Semantic Diff tab
    pub diff_changes: Vec<SymbolDiff>,
    pub diff_semver: SemVerImpact,
    pub diff_scroll: u16,

    // Benchmarks & MCP tab
    pub bench_report: Option<BenchReport>,
    pub mcp_summary: McpMetricsSummary,
}

impl App {
    pub fn load(root: impl AsRef<Path>) -> Self {
        let root = root.as_ref().to_path_buf();
        let mut app = Self {
            root: root.clone(),
            lt_initialized: root.join(".lt").exists(),
            tab: Tab::Workspaces,
            should_quit: false,
            status_msg: "Ready".to_string(),
            workspaces: Vec::new(),
            ws_idx: 0,
            ws_history: Vec::new(),
            files: Vec::new(),
            file_idx: 0,
            exported_only: false,
            skeleton_preview: None,
            skeleton_scroll: 0,
            diff_changes: Vec::new(),
            diff_semver: SemVerImpact::None,
            diff_scroll: 0,
            bench_report: None,
            mcp_summary: McpMetricsSummary::default(),
        };
        app.refresh_all();
        app
    }

    pub fn refresh_all(&mut self) {
        self.lt_initialized = self.root.join(".lt").exists();
        if !self.lt_initialized {
            self.workspaces.clear();
            self.ws_history.clear();
            self.files.clear();
            self.skeleton_preview = None;
            self.diff_changes.clear();
            self.bench_report = None;
            self.status_msg = "Not initialized — run `lt init` here or press q to quit".to_string();
            return;
        }
        self.files = collect_source_files(&self.root);
        if self.file_idx >= self.files.len() {
            self.file_idx = 0;
        }
        self.load_workspaces();
        self.load_selected_skeleton();
        self.load_selected_diff();
        self.load_mcp_summary();
        if self.tab == Tab::Benchmarks {
            self.bench_report = compute_bench_report(&self.root).ok();
        }
    }

    fn load_workspaces(&mut self) {
        let lt_dir = self.root.join(".lt");
        if !lt_dir.exists() {
            self.workspaces.clear();
            self.ws_history.clear();
            return;
        }
        if let Ok(store) = WorkspaceStore::open(&lt_dir) {
            if let Ok(list) = store.list_workspaces() {
                self.workspaces = list;
                if self.ws_idx >= self.workspaces.len() {
                    self.ws_idx = 0;
                }
                self.load_selected_history(&store);
            }
        }
    }

    fn load_selected_history(&mut self, store: &WorkspaceStore) {
        if let Some(ws) = self.workspaces.get(self.ws_idx) {
            self.ws_history = store
                .workspace_history(&ws.workspace_id)
                .unwrap_or_default();
        } else {
            self.ws_history.clear();
        }
    }

    fn load_selected_skeleton(&mut self) {
        self.skeleton_scroll = 0;
        let Some(path) = self.files.get(self.file_idx) else {
            self.skeleton_preview = None;
            return;
        };
        let rel = path
            .strip_prefix(&self.root)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/");
        let Some(lang) = detect_language(&rel) else {
            self.skeleton_preview = None;
            return;
        };
        let Ok(src) = std::fs::read_to_string(path) else {
            self.skeleton_preview = None;
            return;
        };
        let raw_tokens = count_bpe_tokens(&src);
        let engine = AstEngine::new();
        if let Ok(skel) = engine.extract_skeleton_with_options(&rel, &src, lang, self.exported_only)
        {
            let skeleton_tokens = count_bpe_tokens(&skel.skeleton_code);
            self.skeleton_preview = Some(SkeletonPreview {
                rel_path: rel,
                raw_tokens,
                skeleton_tokens,
                symbol_count: skel.symbols.len(),
                code: skel.skeleton_code,
            });
        } else {
            self.skeleton_preview = None;
        }
    }

    fn load_selected_diff(&mut self) {
        self.diff_changes.clear();
        self.diff_semver = SemVerImpact::None;
        self.diff_scroll = 0;

        let lt_dir = self.root.join(".lt");
        if !lt_dir.exists() {
            return;
        }
        let Some(ws) = self.workspaces.get(self.ws_idx) else {
            return;
        };
        let Ok(store) = WorkspaceStore::open(&lt_dir) else {
            return;
        };
        let Ok(base_files) = store.flatten_tree_files(&ws.base_tree) else {
            return;
        };
        let Ok(head_files) = store.flatten_tree_files(&ws.head_tree) else {
            return;
        };

        let mut all_paths = BTreeSet::new();
        all_paths.extend(base_files.keys().cloned());
        all_paths.extend(head_files.keys().cloned());

        let mut head_sources = Vec::new();
        for (p, h) in &head_files {
            if detect_language(p).is_some() {
                if let Ok(bytes) = store.cas().get(h) {
                    head_sources.push((p.clone(), String::from_utf8_lossy(&bytes).to_string()));
                }
            }
        }
        let corpus: Vec<(&str, &str)> = head_sources
            .iter()
            .map(|(p, s)| (p.as_str(), s.as_str()))
            .collect();

        let engine = AstEngine::new();
        for path in all_paths {
            let Some(lang) = detect_language(&path) else {
                continue;
            };
            let b_hash = base_files.get(&path);
            let h_hash = head_files.get(&path);
            if b_hash == h_hash {
                continue;
            }
            let old_src = match b_hash {
                Some(h) => store
                    .cas()
                    .get(h)
                    .map(|b| String::from_utf8_lossy(&b).to_string())
                    .unwrap_or_default(),
                None => String::new(),
            };
            let new_src = match h_hash {
                Some(h) => store
                    .cas()
                    .get(h)
                    .map(|b| String::from_utf8_lossy(&b).to_string())
                    .unwrap_or_default(),
                None => String::new(),
            };
            if let Ok(report) =
                semantic_diff_file(&engine, &path, &old_src, &new_src, lang, &corpus)
            {
                self.diff_semver = self.diff_semver.max(report.overall_semver);
                self.diff_changes.extend(report.changes);
            }
        }
    }

    fn load_mcp_summary(&mut self) {
        let mut summary = McpMetricsSummary::default();
        let path = self.root.join(".lt").join("metrics.jsonl");
        let Ok(content) = std::fs::read_to_string(path) else {
            self.mcp_summary = summary;
            return;
        };
        let mut map: BTreeMap<String, (usize, usize, usize)> = BTreeMap::new();
        for line in content.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Ok(ev) = serde_json::from_str::<MetricEvent>(trimmed) {
                summary.total_calls += 1;
                summary.total_raw += ev.raw_tokens;
                summary.total_served += ev.served_tokens;
                let e = map.entry(ev.tool).or_insert((0, 0, 0));
                e.0 += 1;
                e.1 += ev.raw_tokens;
                e.2 += ev.served_tokens;
            }
        }
        summary.by_tool = map
            .into_iter()
            .map(|(t, (c, r, s))| (t, c, r, s))
            .collect();
        self.mcp_summary = summary;
    }

    /// Processes a single key press, returning `true` if handled.
    pub fn handle_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Char('q') | KeyCode::Esc => {
                self.should_quit = true;
            }
            KeyCode::Char('1') => self.set_tab(Tab::Workspaces),
            KeyCode::Char('2') => self.set_tab(Tab::Skeletons),
            KeyCode::Char('3') => self.set_tab(Tab::SemanticDiff),
            KeyCode::Char('4') => self.set_tab(Tab::Benchmarks),
            KeyCode::Tab => {
                let next = self.tab.next();
                self.set_tab(next);
            }
            KeyCode::BackTab => {
                let prev = self.tab.prev();
                self.set_tab(prev);
            }
            KeyCode::Char('r') => {
                self.refresh_all();
                self.status_msg = "Refreshed repository state".to_string();
            }
            KeyCode::Down | KeyCode::Char('j') => self.move_down(),
            KeyCode::Up | KeyCode::Char('k') => self.move_up(),
            KeyCode::PageDown => self.scroll_down(10),
            KeyCode::PageUp => self.scroll_up(10),
            KeyCode::Char('e') if self.tab == Tab::Skeletons => {
                self.exported_only = !self.exported_only;
                self.load_selected_skeleton();
                self.status_msg = format!(
                    "Skeleton filter: {}",
                    if self.exported_only {
                        "exported symbols only"
                    } else {
                        "all symbols"
                    }
                );
            }
            KeyCode::Char('s') if self.tab == Tab::Workspaces => {
                self.action_snapshot();
            }
            KeyCode::Char('v') if self.tab == Tab::Workspaces => {
                self.action_verify();
            }
            KeyCode::Char('u') if self.tab == Tab::Workspaces => {
                self.action_undo();
            }
            _ => {}
        }
    }

    fn set_tab(&mut self, tab: Tab) {
        self.tab = tab;
        if tab == Tab::Benchmarks && self.bench_report.is_none() {
            self.bench_report = compute_bench_report(&self.root).ok();
        }
    }

    fn move_down(&mut self) {
        match self.tab {
            Tab::Workspaces => {
                if !self.workspaces.is_empty() && self.ws_idx + 1 < self.workspaces.len() {
                    self.ws_idx += 1;
                    if let Ok(store) = WorkspaceStore::open(self.root.join(".lt")) {
                        self.load_selected_history(&store);
                    }
                    self.load_selected_diff();
                }
            }
            Tab::Skeletons => {
                if !self.files.is_empty() && self.file_idx + 1 < self.files.len() {
                    self.file_idx += 1;
                    self.load_selected_skeleton();
                }
            }
            Tab::SemanticDiff => self.scroll_down(1),
            Tab::Benchmarks => {}
        }
    }

    fn move_up(&mut self) {
        match self.tab {
            Tab::Workspaces => {
                if self.ws_idx > 0 {
                    self.ws_idx -= 1;
                    if let Ok(store) = WorkspaceStore::open(self.root.join(".lt")) {
                        self.load_selected_history(&store);
                    }
                    self.load_selected_diff();
                }
            }
            Tab::Skeletons => {
                if self.file_idx > 0 {
                    self.file_idx -= 1;
                    self.load_selected_skeleton();
                }
            }
            Tab::SemanticDiff => self.scroll_up(1),
            Tab::Benchmarks => {}
        }
    }

    fn scroll_down(&mut self, lines: u16) {
        match self.tab {
            Tab::Skeletons => self.skeleton_scroll = self.skeleton_scroll.saturating_add(lines),
            Tab::SemanticDiff => self.diff_scroll = self.diff_scroll.saturating_add(lines),
            _ => {}
        }
    }

    fn scroll_up(&mut self, lines: u16) {
        match self.tab {
            Tab::Skeletons => self.skeleton_scroll = self.skeleton_scroll.saturating_sub(lines),
            Tab::SemanticDiff => self.diff_scroll = self.diff_scroll.saturating_sub(lines),
            _ => {}
        }
    }

    fn action_snapshot(&mut self) {
        let Some(ws) = self.workspaces.get(self.ws_idx).cloned() else {
            self.status_msg = "No workspace selected".to_string();
            return;
        };
        let lt_dir = self.root.join(".lt");
        match WorkspaceStore::open(&lt_dir)
            .and_then(|s| s.record_snapshot(&self.root, &ws.workspace_id, "tui-snapshot"))
        {
            Ok(updated) => {
                self.status_msg = format!(
                    "Snapshot '{}' -> tree {}",
                    updated.workspace_id,
                    short_hash(&updated.head_tree)
                );
                self.load_workspaces();
                self.load_selected_diff();
            }
            Err(e) => self.status_msg = format!("Snapshot error: {e}"),
        }
    }

    fn action_verify(&mut self) {
        let Some(ws) = self.workspaces.get(self.ws_idx).cloned() else {
            self.status_msg = "No workspace selected".to_string();
            return;
        };
        let lt_dir = self.root.join(".lt");
        let Ok(store) = WorkspaceStore::open(&lt_dir) else {
            self.status_msg = "Failed to open .lt store".to_string();
            return;
        };
        let backend = LocalCowBackend::new();
        match verify_workspace(&store, &backend, &self.root, &ws.workspace_id, "cargo test --workspace") {
            Ok((gate, _)) => {
                self.status_msg = format!(
                    "PromotionGate {} for '{}' ({} ms)",
                    if gate.passed { "PASSED" } else { "FAILED" },
                    gate.workspace_id,
                    gate.duration_ms
                );
                self.load_workspaces();
            }
            Err(e) => self.status_msg = format!("Verify error: {e}"),
        }
    }

    fn action_undo(&mut self) {
        let Some(ws) = self.workspaces.get(self.ws_idx).cloned() else {
            self.status_msg = "No workspace selected".to_string();
            return;
        };
        let lt_dir = self.root.join(".lt");
        match WorkspaceStore::open(&lt_dir).and_then(|s| s.undo_workspace(&ws.workspace_id)) {
            Ok(updated) => {
                self.status_msg = format!(
                    "Undid '{}' -> tree {}",
                    updated.workspace_id,
                    short_hash(&updated.head_tree)
                );
                self.load_workspaces();
                self.load_selected_diff();
            }
            Err(e) => self.status_msg = format!("Undo error: {e}"),
        }
    }

    /// Renders the full TUI frame.
    pub fn draw(&self, frame: &mut Frame) {
        let area = frame.area();
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(3),
                Constraint::Min(0),
                Constraint::Length(2),
            ])
            .split(area);

        self.draw_header(frame, chunks[0]);
        match self.tab {
            Tab::Workspaces => self.draw_workspaces(frame, chunks[1]),
            Tab::Skeletons => self.draw_skeletons(frame, chunks[1]),
            Tab::SemanticDiff => self.draw_semantic_diff(frame, chunks[1]),
            Tab::Benchmarks => self.draw_benchmarks(frame, chunks[1]),
        }
        self.draw_footer(frame, chunks[2]);
    }

    fn draw_header(&self, frame: &mut Frame, area: Rect) {
        let titles: Vec<Line> = Tab::ALL.iter().map(|t| Line::from(t.title())).collect();
        let badge = self
            .bench_report
            .as_ref()
            .map(|r| format!(" Lattice (lt) | -{:.1}% BPE tokens ", r.total_reduction_pct))
            .unwrap_or_else(|| " Lattice (lt) ".to_string());

        let tabs = Tabs::new(titles)
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_type(BorderType::Rounded)
                    .border_style(Style::default().fg(Color::Cyan))
                    .title(Span::styled(
                        badge,
                        Style::default()
                            .fg(Color::Cyan)
                            .add_modifier(Modifier::BOLD),
                    )),
            )
            .select(self.tab as usize)
            .style(Style::default().fg(Color::DarkGray))
            .highlight_style(
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD),
            );
        frame.render_widget(tabs, area);
    }

    fn draw_workspaces(&self, frame: &mut Frame, area: Rect) {
        if !self.lt_initialized {
            let msg = Paragraph::new("No .lt directory found here.\nRun `lt init` to initialize a co-located Lattice repository.")
                .block(
                    Block::default()
                        .borders(Borders::ALL)
                        .border_type(BorderType::Rounded)
                        .title(" Workspaces "),
                );
            frame.render_widget(msg, area);
            return;
        }

        let cols = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(38), Constraint::Percentage(62)])
            .split(area);

        let items: Vec<ListItem> = self
            .workspaces
            .iter()
            .enumerate()
            .map(|(i, ws)| {
                let mark = if ws.verified { "✓" } else { "○" };
                let mark_color = if ws.verified {
                    Color::Green
                } else {
                    Color::Yellow
                };
                let selected = i == self.ws_idx;
                let prefix = if selected { "▶ " } else { "  " };
                let line = Line::from(vec![
                    Span::styled(prefix, Style::default().fg(Color::Cyan)),
                    Span::styled(format!("{mark} "), Style::default().fg(mark_color)),
                    Span::styled(
                        ws.workspace_id.clone(),
                        Style::default().add_modifier(if selected {
                            Modifier::BOLD
                        } else {
                            Modifier::empty()
                        }),
                    ),
                    Span::styled(
                        format!("  {}", short_hash(&ws.head_tree)),
                        Style::default().fg(Color::DarkGray),
                    ),
                ]);
                ListItem::new(line)
            })
            .collect();

        let list = List::new(items).block(
            Block::default()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .title(format!(" Agent Workspaces ({}) ", self.workspaces.len())),
        );
        frame.render_widget(list, cols[0]);

        let mut detail_lines = Vec::new();
        if let Some(ws) = self.workspaces.get(self.ws_idx) {
            detail_lines.push(Line::from(vec![
                Span::styled("Workspace:  ", Style::default().fg(Color::DarkGray)),
                Span::styled(&ws.workspace_id, Style::default().add_modifier(Modifier::BOLD)),
                Span::raw(format!("  (agent: {})", ws.agent_id)),
            ]));
            detail_lines.push(Line::from(vec![
                Span::styled("Branch:     ", Style::default().fg(Color::DarkGray)),
                Span::raw(ws.git_branch.as_deref().unwrap_or("standalone")),
            ]));
            detail_lines.push(Line::from(vec![
                Span::styled("Head Tree:  ", Style::default().fg(Color::DarkGray)),
                Span::styled(short_hash(&ws.head_tree), Style::default().fg(Color::Cyan)),
                Span::raw("   Base: "),
                Span::raw(short_hash(&ws.base_tree)),
            ]));
            detail_lines.push(Line::from(vec![
                Span::styled("Gate:       ", Style::default().fg(Color::DarkGray)),
                if ws.verified {
                    Span::styled("VERIFIED ✓", Style::default().fg(Color::Green).add_modifier(Modifier::BOLD))
                } else {
                    Span::styled("UNVERIFIED ○", Style::default().fg(Color::Yellow))
                },
                Span::raw(format!("   Conflicts: {}", ws.conflicts.len())),
            ]));
            if let Some(gate) = &ws.last_gate {
                detail_lines.push(Line::from(vec![
                    Span::styled("Attest:     ", Style::default().fg(Color::DarkGray)),
                    Span::raw(format!(
                        "{} ({} ms, `{}`)",
                        short_hash(&gate.attestation_hash),
                        gate.duration_ms,
                        gate.command
                    )),
                ]));
            }
            detail_lines.push(Line::from(""));
            detail_lines.push(Line::from(Span::styled(
                format!("Operation Log ({} entries):", self.ws_history.len()),
                Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD),
            )));
            for (op_hash, op) in self.ws_history.iter().take(20) {
                let desc = match &op.kind {
                    OperationKind::WorkspaceCreated { .. } => "WorkspaceCreated".to_string(),
                    OperationKind::SnapshotRecorded { message, .. } => {
                        format!("SnapshotRecorded: {message}")
                    }
                    OperationKind::WorkspaceRebased {
                        onto_workspace,
                        conflicts_count,
                        ..
                    } => format!("WorkspaceRebased -> {onto_workspace} ({conflicts_count} conflicts)"),
                    OperationKind::OperationRestored { restored_op, .. } => {
                        format!("OperationRestored -> {}", short_hash(restored_op))
                    }
                    OperationKind::WorkspacesMerged {
                        source_workspace,
                        conflicts_count,
                        ..
                    } => format!("WorkspacesMerged <- {source_workspace} ({conflicts_count} conflicts)"),
                    OperationKind::VerificationRecorded { gate, .. } => format!(
                        "VerificationRecorded ({}, {})",
                        if gate.passed { "PASSED" } else { "FAILED" },
                        short_hash(&gate.attestation_hash)
                    ),
                };
                detail_lines.push(Line::from(vec![
                    Span::styled(
                        format!("  {}  ", short_hash(op_hash)),
                        Style::default().fg(Color::DarkGray),
                    ),
                    Span::raw(desc),
                ]));
            }
        } else {
            detail_lines.push(Line::from("No workspaces yet. Run `lt ws create <agent>`."));
        }

        let detail = Paragraph::new(detail_lines)
            .wrap(Wrap { trim: false })
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_type(BorderType::Rounded)
                    .title(" Workspace Details & Operation Log "),
            );
        frame.render_widget(detail, cols[1]);
    }

    fn draw_skeletons(&self, frame: &mut Frame, area: Rect) {
        let cols = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(34), Constraint::Percentage(66)])
            .split(area);

        let items: Vec<ListItem> = self
            .files
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let rel = p
                    .strip_prefix(&self.root)
                    .unwrap_or(p)
                    .to_string_lossy()
                    .replace('\\', "/");
                let selected = i == self.file_idx;
                let prefix = if selected { "▶ " } else { "  " };
                ListItem::new(Line::from(vec![
                    Span::styled(prefix, Style::default().fg(Color::Cyan)),
                    Span::styled(
                        rel,
                        Style::default().add_modifier(if selected {
                            Modifier::BOLD
                        } else {
                            Modifier::empty()
                        }),
                    ),
                ]))
            })
            .collect();

        let list = List::new(items).block(
            Block::default()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .title(format!(" Source Files ({}) ", self.files.len())),
        );
        frame.render_widget(list, cols[0]);

        let (title, body) = if let Some(prev) = &self.skeleton_preview {
            let pct = if prev.raw_tokens > 0 {
                100.0 * (prev.raw_tokens.saturating_sub(prev.skeleton_tokens)) as f64
                    / prev.raw_tokens as f64
            } else {
                0.0
            };
            (
                format!(
                    " {} | {} symbols | {} -> {} BPE tokens (-{:.1}%) {} ",
                    prev.rel_path,
                    prev.symbol_count,
                    prev.raw_tokens,
                    prev.skeleton_tokens,
                    pct,
                    if self.exported_only { "[exported]" } else { "" }
                ),
                prev.code.clone(),
            )
        } else {
            (" Skeleton Preview ".to_string(), "Select a supported source file.".to_string())
        };

        let preview = Paragraph::new(body)
            .scroll((self.skeleton_scroll, 0))
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_type(BorderType::Rounded)
                    .title(Span::styled(title, Style::default().fg(Color::Green))),
            );
        frame.render_widget(preview, cols[1]);
    }

    fn draw_semantic_diff(&self, frame: &mut Frame, area: Rect) {
        let ws_name = self
            .workspaces
            .get(self.ws_idx)
            .map(|w| w.workspace_id.as_str())
            .unwrap_or("none");

        let mut lines = Vec::new();
        if self.diff_changes.is_empty() {
            lines.push(Line::from(format!(
                "Workspace '{ws_name}': No AST logic mutations between base_tree and head_tree."
            )));
        } else {
            lines.push(Line::from(vec![
                Span::styled("Overall SemVer Impact: ", Style::default().fg(Color::DarkGray)),
                Span::styled(
                    format!("{:?}", self.diff_semver),
                    Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD),
                ),
            ]));
            lines.push(Line::from(""));
            for c in &self.diff_changes {
                let (tag, color) = match c.change {
                    DiffKind::Added => ("[ADDED]", Color::Green),
                    DiffKind::Removed => ("[REMOVED]", Color::Red),
                    DiffKind::ModifiedSignature => ("[MODIFIED SIG]", Color::Magenta),
                    DiffKind::ModifiedLogic => ("[MODIFIED LOGIC]", Color::Yellow),
                    DiffKind::Reformatted => ("[REFORMATTED]", Color::DarkGray),
                };
                lines.push(Line::from(vec![
                    Span::styled(format!("{tag:<17} "), Style::default().fg(color).add_modifier(Modifier::BOLD)),
                    Span::styled(&c.name, Style::default().add_modifier(Modifier::BOLD)),
                    Span::raw(format!("  ({:?} in {})", c.kind, c.file_path)),
                ]));
                if !c.impacted_callers.is_empty() {
                    lines.push(Line::from(Span::styled(
                        format!("                  callers: {}", c.impacted_callers.join(", ")),
                        Style::default().fg(Color::Cyan),
                    )));
                }
            }
        }

        let widget = Paragraph::new(lines)
            .scroll((self.diff_scroll, 0))
            .wrap(Wrap { trim: false })
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_type(BorderType::Rounded)
                    .title(format!(" Semantic Diff (workspace: {ws_name}) ")),
            );
        frame.render_widget(widget, area);
    }

    fn draw_benchmarks(&self, frame: &mut Frame, area: Rect) {
        let cols = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Percentage(62), Constraint::Percentage(38)])
            .split(area);

        let mut bench_lines = Vec::new();
        if let Some(r) = &self.bench_report {
            bench_lines.push(Line::from(vec![
                Span::styled("Tokenizer: ", Style::default().fg(Color::DarkGray)),
                Span::styled(r.tokenizer, Style::default().fg(Color::Cyan)),
                Span::raw(format!(
                    "   |   {} files, {} symbols   |   {} -> {} tokens (",
                    r.total_files, r.total_symbols, r.total_raw_tokens, r.total_skeleton_tokens
                )),
                Span::styled(
                    format!("-{:.1}%", r.total_reduction_pct),
                    Style::default().fg(Color::Green).add_modifier(Modifier::BOLD),
                ),
                Span::raw(")"),
            ]));
            if let (Some(cold), Some(warm), Some(sp)) =
                (r.snapshot_cold_ms, r.snapshot_warm_ms, r.snapshot_speedup)
            {
                bench_lines.push(Line::from(format!(
                    "Stat Cache: cold {cold:.2} ms -> warm {warm:.2} ms ({sp:.1}x faster)"
                )));
            }
            bench_lines.push(Line::from(""));
            for row in &r.rows {
                let bars = ((row.reduction_pct / 5.0).round() as usize).min(20);
                let bar = "█".repeat(bars);
                bench_lines.push(Line::from(vec![
                    Span::styled(format!("{:<12} ", row.group), Style::default().add_modifier(Modifier::BOLD)),
                    Span::raw(format!(
                        "{:>2} files  {:>5} -> {:>4} tok  ",
                        row.files, row.raw_tokens, row.skeleton_tokens
                    )),
                    Span::styled(format!("-{:>4.1}% ", row.reduction_pct), Style::default().fg(Color::Green)),
                    Span::styled(bar, Style::default().fg(Color::Cyan)),
                ]));
            }
        } else {
            bench_lines.push(Line::from("No benchmark data available."));
        }

        let bench_widget = Paragraph::new(bench_lines).block(
            Block::default()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .title(" Repository BPE Token Savings (o200k_base) "),
        );
        frame.render_widget(bench_widget, cols[0]);

        let mut mcp_lines = Vec::new();
        if self.mcp_summary.total_calls == 0 {
            mcp_lines.push(Line::from(
                "No MCP session telemetry recorded yet (.lt/metrics.jsonl).",
            ));
        } else {
            let saved = self
                .mcp_summary
                .total_raw
                .saturating_sub(self.mcp_summary.total_served);
            let pct = if self.mcp_summary.total_raw > 0 {
                100.0 * saved as f64 / self.mcp_summary.total_raw as f64
            } else {
                0.0
            };
            mcp_lines.push(Line::from(format!(
                "MCP Calls: {} | {} raw -> {} served ({} saved, -{:.1}%)",
                self.mcp_summary.total_calls,
                self.mcp_summary.total_raw,
                self.mcp_summary.total_served,
                saved,
                pct
            )));
            for (tool, calls, raw, served) in &self.mcp_summary.by_tool {
                mcp_lines.push(Line::from(format!(
                    "  {tool:<24} {calls:>3} calls | {raw} -> {served} tokens"
                )));
            }
        }

        let mcp_widget = Paragraph::new(mcp_lines).block(
            Block::default()
                .borders(Borders::ALL)
                .border_type(BorderType::Rounded)
                .title(" Live MCP Session Telemetry "),
        );
        frame.render_widget(mcp_widget, cols[1]);
    }

    fn draw_footer(&self, frame: &mut Frame, area: Rect) {
        let keys = match self.tab {
            Tab::Workspaces => "q: quit | 1-4/Tab: switch | j/k: select | s: snapshot | v: verify | u: undo | r: refresh",
            Tab::Skeletons => "q: quit | 1-4/Tab: switch | j/k: file | PgUp/PgDn: scroll | e: exported-only | r: refresh",
            Tab::SemanticDiff => "q: quit | 1-4/Tab: switch | j/k/PgUp/PgDn: scroll | r: refresh",
            Tab::Benchmarks => "q: quit | 1-4/Tab: switch | r: recompute",
        };
        let text = vec![
            Line::from(Span::styled(keys, Style::default().fg(Color::DarkGray))),
            Line::from(Span::styled(
                format!("Status: {}", self.status_msg),
                Style::default().fg(Color::Cyan),
            )),
        ];
        frame.render_widget(Paragraph::new(text), area);
    }
}

fn short_hash(hash: &ObjectHash) -> &str {
    let s = hash.as_str();
    if s.len() >= 12 {
        &s[..12]
    } else {
        s
    }
}

/// Launches the interactive Bubble-Tea-style `ratatui` TUI for Lattice.
pub fn run_tui(root: &Path) -> anyhow::Result<()> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let mut app = App::load(root);
    let res = run_event_loop(&mut terminal, &mut app);

    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
    terminal.show_cursor()?;

    res
}

fn run_event_loop(
    terminal: &mut Terminal<CrosstermBackend<io::Stdout>>,
    app: &mut App,
) -> anyhow::Result<()> {
    loop {
        terminal.draw(|f| app.draw(f))?;
        if app.should_quit {
            return Ok(());
        }
        if event::poll(Duration::from_millis(200))? {
            if let Event::Key(key) = event::read()? {
                if key.kind == KeyEventKind::Press {
                    app.handle_key(key.code);
                }
            }
        }
    }
}
