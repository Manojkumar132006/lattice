import { CliCommand, CrateInfo, LanguageSupport } from '../types';

export const REPO_URL = 'https://github.com/Manojkumar132006/lattice';
export const HOMEBREW_INSTALL = 'brew install Manojkumar132006/tap/lattice';
export const CARGO_INSTALL = 'cargo install --path crates/lt-cli';

export const CRATES: CrateInfo[] = [
  {
    name: 'lt-core',
    path: 'crates/lt-core',
    layer: 'Core',
    summary: 'Pure domain models for Token Trees, Symbols, AgentWorkspaces, Operations, and PromotionGates.',
    highlights: ['TokenNode', 'Symbol', 'AgentWorkspace', 'Operation', 'PromotionGate'],
  },
  {
    name: 'lt-ast',
    path: 'crates/lt-ast',
    layer: 'Engine',
    summary: 'Tree-sitter parser with declarative .scm queries, dual sig/body logic hashing, skeletons, slices, semantic diff, and 3-way merge.',
    highlights: ['10 languages', 'Dual AST Logic Hash', 'SymbolSkeleton', 'Semantic Merge'],
  },
  {
    name: 'lt-store',
    path: 'crates/lt-store',
    layer: 'Engine',
    summary: 'Atomic SHA-256 content-addressed store, hierarchical Merkle trees, Stat Cache, append-only Operation Log, rebase, and undo.',
    highlights: ['SHA-256 CAS', 'Merkle trees', '3.4x Stat Cache', 'Semantic Rebase & Undo'],
  },
  {
    name: 'lt-git',
    path: 'crates/lt-git',
    layer: 'Engine',
    summary: 'Pure-Rust gix-first co-located Git bridge managing refs/lattice/* without mutating .git/HEAD.',
    highlights: ['Co-located .git + .lt', 'refs/lattice/*', 'Optional git CLI fallback'],
  },
  {
    name: 'lt-mcp',
    path: 'crates/lt-mcp',
    layer: 'Interface',
    summary: 'Prefix-cache-aware Model Context Protocol stdio server with o200k_base token telemetry.',
    highlights: ['lt_workspace_snapshot', 'lt_get_symbol_skeleton', 'lt_get_token_slice', 'lt_semantic_diff'],
  },
  {
    name: 'lt-sandbox',
    path: 'crates/lt-sandbox',
    layer: 'Engine',
    summary: 'Ephemeral Copy-on-Write verification sandboxes for running tests and recording PromotionGate proofs.',
    highlights: ['LocalCowBackend', 'OciSandboxBackend', 'Protected branch gate'],
  },
  {
    name: 'lt-cli',
    path: 'crates/lt-cli',
    layer: 'Interface',
    summary: 'The lt binary, interactive Ratatui TUI, benchmark runner (lt bench), and MCP telemetry viewer.',
    highlights: ['Interactive TUI', 'lt bench', 'lt metrics', '50ms watch daemon'],
  },
];

export const LANGUAGES: LanguageSupport[] = [
  { language: 'Rust', extensions: '.rs', symbols: 'Function, Method, Struct, Enum, Trait' },
  { language: 'TypeScript', extensions: '.ts, .tsx', symbols: 'Function, Method, Class, Interface, Enum' },
  { language: 'JavaScript', extensions: '.js, .jsx, .mjs, .cjs', symbols: 'Function, Method, Class' },
  { language: 'Python', extensions: '.py', symbols: 'Function, Method, Class' },
  { language: 'Go', extensions: '.go', symbols: 'Function, Method, Struct' },
  { language: 'Java', extensions: '.java', symbols: 'Method, Class, Interface, Enum' },
  { language: 'C', extensions: '.c, .h', symbols: 'Function, Struct, Enum' },
  { language: 'C++', extensions: '.cpp, .cc, .cxx, .hpp, .hh', symbols: 'Function, Method, Class, Struct, Enum' },
  { language: 'C#', extensions: '.cs', symbols: 'Method, Class, Interface, Struct, Enum' },
  { language: 'Ruby', extensions: '.rb', symbols: 'Method, Class' },
];

export const CLI_COMMANDS: CliCommand[] = [
  {
    name: 'lt init',
    usage: 'lt init [path]',
    group: 'Core',
    summary: 'Initialize a new Lattice repository (.lt/) co-located alongside .git/ without modifying branches or history.',
    example: 'lt init .',
  },
  {
    name: 'lt (TUI)',
    usage: 'lt',
    group: 'Core',
    summary: 'Launch the interactive Ratatui terminal UI when invoked with no subcommand.',
    example: 'lt',
  },
  {
    name: 'lt status',
    usage: 'lt status',
    group: 'Core',
    summary: 'Show the semantic status of modified symbols in the repository.',
    example: 'lt status',
  },
  {
    name: 'lt ws create',
    usage: 'lt ws create <agent_id> [--name <name>]',
    group: 'Workspaces',
    summary: 'Create an isolated AgentWorkspace pinned to a TokenTree snapshot without mutating .git/HEAD.',
    flags: ['--name <name>'],
    example: 'lt ws create codex --name auth-refactor',
  },
  {
    name: 'lt ws list',
    usage: 'lt ws list',
    group: 'Workspaces',
    summary: 'List all active agent workspaces and their current heads.',
    example: 'lt ws list',
  },
  {
    name: 'lt ws status',
    usage: 'lt ws status <workspace_id>',
    group: 'Workspaces',
    summary: 'Inspect a workspace status and its CAS-chained Operation Log history.',
    example: 'lt ws status auth-refactor',
  },
  {
    name: 'lt ws snapshot',
    usage: 'lt ws snapshot <workspace_id> [-m <message>]',
    group: 'Workspaces',
    summary: 'Record a new TokenTree snapshot into a workspace Operation Log using the Stat Cache.',
    flags: ['-m, --message <message>'],
    example: 'lt ws snapshot claude -m "refactor token parser"',
  },
  {
    name: 'lt ws merge',
    usage: 'lt ws merge <target_ws> <source_ws> [--base-tree <hash>]',
    group: 'Workspaces',
    summary: 'Semantically merge a source workspace into a target workspace at the symbol level.',
    flags: ['--base-tree <hash>'],
    example: 'lt ws merge main auth-refactor',
  },
  {
    name: 'lt ws promote',
    usage: 'lt ws promote <source_ws> --to <target>',
    group: 'Workspaces',
    summary: 'Promote a verified workspace into a target branch. Blocks unverified promotions to protected branches (main, master, production).',
    flags: ['--to <target>'],
    example: 'lt ws promote auth-refactor --to main',
  },
  {
    name: 'lt watch',
    usage: 'lt watch <workspace_id> [--debounce-ms <ms>]',
    group: 'Workspaces',
    summary: 'Watch OS file events and automatically record incremental TokenTree snapshots.',
    flags: ['--debounce-ms <ms> (default: 50)'],
    example: 'lt watch claude --debounce-ms 50',
  },
  {
    name: 'lt verify',
    usage: 'lt verify <workspace_id> [--cmd <command>]',
    group: 'Workspaces',
    summary: 'Materialize a workspace into an ephemeral CoW sandbox, execute the verification command, and record a PromotionGate proof.',
    flags: ['--cmd <command> (default: "cargo test --workspace")'],
    example: 'lt verify auth-refactor --cmd "cargo test --workspace"',
  },
  {
    name: 'lt diff',
    usage: 'lt diff [old_file] [new_file] [--ws <workspace_id>]',
    group: 'Semantic VCS',
    summary: 'Inspect symbol-level semantic diffs, SemVer impact, and caller blast radius across files or a workspace.',
    flags: ['--ws <workspace_id>'],
    example: 'lt diff --ws claude',
  },
  {
    name: 'lt merge',
    usage: 'lt merge <base> <ours> <theirs>',
    group: 'Semantic VCS',
    summary: 'Run a 3-way symbol-level semantic merge across base, ours, and theirs source files.',
    example: 'lt merge base.rs ours.rs theirs.rs',
  },
  {
    name: 'lt rebase',
    usage: 'lt rebase <workspace_id> --onto <target> [--force]',
    group: 'Semantic VCS',
    summary: 'Semantically rebase a workspace onto another workspace head_tree, recording first-class Semantic Conflicts without aborting.',
    flags: ['--onto <target>', '--force'],
    example: 'lt rebase auth-refactor --onto main',
  },
  {
    name: 'lt undo',
    usage: 'lt undo <workspace_id>',
    group: 'Semantic VCS',
    summary: 'Revert a workspace to its previous immutable Operation in the Operation Log.',
    example: 'lt undo auth-refactor',
  },
  {
    name: 'lt skeleton',
    usage: 'lt skeleton <file> [--exported-only]',
    group: 'AI & Telemetry',
    summary: 'Extract a high-density Tree-sitter symbol skeleton with function bodies stripped.',
    flags: ['--exported-only'],
    example: 'lt skeleton crates/lt-core/src/lib.rs --exported-only',
  },
  {
    name: 'lt mcp',
    usage: 'lt mcp',
    group: 'AI & Telemetry',
    summary: 'Start the prefix-stable Model Context Protocol stdio server exposing Lattice tools to coding agents.',
    example: 'lt mcp',
  },
  {
    name: 'lt bench',
    usage: 'lt bench [--json]',
    group: 'AI & Telemetry',
    summary: 'Benchmark real tiktoken o200k_base BPE token savings and cold/warm Stat Cache latency on this repository.',
    flags: ['--json'],
    example: 'lt bench --json',
  },
  {
    name: 'lt metrics',
    usage: 'lt metrics',
    group: 'AI & Telemetry',
    summary: 'Summarize recorded MCP token-savings telemetry from .lt/metrics.jsonl.',
    example: 'lt metrics',
  },
];

export const RAW_SAMPLE_CODE = `pub fn compute_logic_hash(node: &SymbolNode) -> LogicHash {
    let mut hasher = Sha256::new();
    let normalized = normalize_ast(node);
    for token in normalized.tokens {
        if token.is_trivia() {
            continue;
        }
        hasher.update(token.kind.as_bytes());
        hasher.update(b":");
        hasher.update(token.canonical_text().as_bytes());
        hasher.update(b";");
    }
    let digest = hasher.finalize();
    LogicHash::from_bytes(digest.into())
}

pub fn semantic_diff(old: &[Symbol], new: &[Symbol]) -> Vec<SymbolDiff> {
    let old_map = index_by_identity(old);
    let new_map = index_by_identity(new);
    let mut changes = Vec::new();
    for (id, sym) in &new_map {
        match old_map.get(id) {
            None => changes.push(SymbolDiff::added(sym)),
            Some(prev) if prev.sig_hash != sym.sig_hash => {
                changes.push(SymbolDiff::modified_sig(prev, sym));
            }
            Some(prev) if prev.body_hash != sym.body_hash => {
                changes.push(SymbolDiff::modified_logic(prev, sym));
            }
            Some(_) => {}
        }
    }
    changes
}`;

export const SKELETON_SAMPLE_CODE = `pub fn compute_logic_hash(node: &SymbolNode) -> LogicHash { /* ... */ }

pub fn semantic_diff(old: &[Symbol], new: &[Symbol]) -> Vec<SymbolDiff> { /* ... */ }`;

export const MCP_CONFIG_JSON = `{
  "mcpServers": {
    "lattice": {
      "command": "lt",
      "args": ["mcp"]
    }
  }
}`;
