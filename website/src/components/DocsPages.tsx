import { useMemo, useState } from 'react';
import { Search, Terminal } from 'lucide-react';
import {
  CARGO_INSTALL,
  CLI_COMMANDS,
  HOMEBREW_INSTALL,
  LANGUAGES,
  MCP_CONFIG_JSON,
} from '../data/siteData';
import { CliCommand, GlossaryTerm } from '../types';
import { CodeBlock } from './CodeBlock';

export function QuickstartGuide() {
  return (
    <div className="prose">
      <h1>Installation & Quickstart</h1>
      <p>
        Lattice runs as a single Rust binary (<code>lt</code>) co-located alongside your existing{' '}
        <code>.git/</code> directory. Zero migration off GitHub, GitLab, or Bitbucket is required.
      </p>

      <h2>Install via Homebrew (macOS / Linux)</h2>
      <CodeBlock code={HOMEBREW_INSTALL} language="bash" label="Homebrew" />

      <h2>Windows (PowerShell — Prebuilt Binary)</h2>
      <p>No Rust, Cargo, or Visual Studio Build Tools required:</p>
      <CodeBlock
        code="irm https://raw.githubusercontent.com/Manojkumar132006/lattice/main/install.ps1 | iex"
        language="powershell"
        label="PowerShell"
      />
      <p>
        Downloads <code>lt.exe</code> to <code>%LOCALAPPDATA%\lattice\bin</code> and adds it to your user{' '}
        <code>PATH</code>. If you use WSL2, you can also run the Homebrew command above.
      </p>

      <h2>Install from Source (Cargo)</h2>
      <p>
        Requires Rust 1.80+ (on Windows, also install{' '}
        <a href="https://visualstudio.microsoft.com/visual-cpp-build-tools/" target="_blank" rel="noreferrer">
          Visual Studio C++ Build Tools
        </a>{' '}
        with the <strong>Desktop development with C++</strong> workload):
      </p>
      <CodeBlock
        code={`git clone https://github.com/Manojkumar132006/lattice.git\ncd lattice\n${CARGO_INSTALL}\nlt --version`}
        language="bash"
        label="Cargo"
      />

      <h2>Initialize in any Git repository</h2>
      <p>
        <code>lt init</code> creates a co-located <code>.lt/</code> directory without touching your Git branches or
        history:
      </p>
      <CodeBlock code={`cd your-repo\nlt init`} language="bash" label="shell" />

      <h2>Extract a Token-Efficient Symbol Skeleton</h2>
      <CodeBlock
        code={`lt skeleton crates/lt-core/src/lib.rs\nlt skeleton crates/lt-core/src/lib.rs --exported-only`}
        language="bash"
        label="shell"
      />

      <h2>Launch the Interactive TUI</h2>
      <p>Run <code>lt</code> with no subcommand to open the Ratatui terminal interface, or inspect commands with <code>--help</code>.</p>
      <CodeBlock code={`lt          # interactive TUI\nlt --help   # command reference`} language="bash" label="shell" />
    </div>
  );
}

export function WorkspacesGuide() {
  return (
    <div className="prose">
      <h1>Agent Workspaces & Promotion Gates</h1>
      <p>
        When multiple coding agents edit a repository in parallel, Lattice isolates every agent inside its own{' '}
        <strong>Agent Workspace</strong> backed by an append-only <strong>Operation Log</strong> and hierarchical
        Merkle trees — without mutating <code>.git/HEAD</code>.
      </p>

      <h2>1. Create Isolated Workspaces</h2>
      <CodeBlock
        code={`lt ws create claude\nlt ws create codex --name auth-refactor\nlt ws list`}
        language="bash"
        label="shell"
      />

      <h2>2. Snapshot or Watch Changes</h2>
      <p>
        Record snapshots manually or let <code>lt watch</code> react to OS file events with a configurable debounce
        (default 50ms). The per-workspace <strong>Stat Cache</strong> skips unchanged files for ~3.4× faster warm
        snapshots.
      </p>
      <CodeBlock
        code={`lt ws snapshot claude -m "refactor token parser"\nlt ws status claude\nlt watch claude --debounce-ms 50`}
        language="bash"
        label="shell"
      />

      <h2>3. Semantic Diff, Merge, Rebase & Undo</h2>
      <p>
        Lattice computes dual AST Logic Hashes (<code>sig_hash</code> + <code>body_hash</code>) to separate
        executable logic mutations from whitespace and formatter churn.
      </p>
      <CodeBlock
        code={`lt diff --ws claude\nlt diff old.rs new.rs\nlt merge base.rs ours.rs theirs.rs\nlt rebase auth-refactor --onto main\nlt undo auth-refactor`}
        language="bash"
        label="shell"
      />

      <h2>4. Verify in a CoW Sandbox Before Promoting</h2>
      <p>
        <code>lt verify</code> materializes a workspace snapshot into an ephemeral Copy-on-Write sandbox (
        <code>lt-sandbox</code>) and records a <strong>Promotion Gate</strong> proof. Unverified workspaces are
        blocked from promoting to protected branches (<code>main</code>, <code>master</code>, <code>production</code>).
      </p>
      <CodeBlock
        code={`lt verify auth-refactor --cmd "cargo test --workspace"\nlt ws promote auth-refactor --to main`}
        language="bash"
        label="shell"
      />
    </div>
  );
}

export function McpGuide() {
  return (
    <div className="prose">
      <h1>MCP Server & Supported Languages</h1>
      <p>
        Lattice ships a static 6-tool, prefix-cache-aware Model Context Protocol stdio server (<code>lt mcp</code>)
        exposing <code>lt_workspace_snapshot</code>, <code>lt_find_symbols</code>, <code>lt_get_symbol_skeleton</code>,{' '}
        <code>lt_get_token_slice</code> (with workspace-biased PageRank ranking), <code>lt_semantic_diff</code>, and{' '}
        <code>lt_workspace_verify</code>.
      </p>

      <h2>One-Command Harness Install</h2>
      <p>
        Register <code>lt mcp</code> (and optionally the <code>PreToolUse</code> steering hook) in one command:
      </p>
      <CodeBlock
        code={`lt install --agent claude --with-hook\n# Also supported: cursor, antigravity, codex, vscode, gemini, windsurf, opencode, all\n# Flags: --global, --path <file>, --bin <cmd>, --dry-run, --json`}
        language="bash"
        label="shell"
      />

      <h2>Manual <code>.mcp.json</code> Configuration</h2>
      <p>Or add the following at your repository root (already included in the Lattice repository):</p>
      <CodeBlock code={MCP_CONFIG_JSON} language="json" label=".mcp.json" />

      <h2>Opt-in <code>PreToolUse</code> Hook</h2>
      <p>
        Use <code>docs/hooks/lt-pretooluse-hook.sh</code> (or pass <code>--with-hook</code> to <code>lt install</code>)
        to nudge agents away from raw source-file reads and grep toward <code>lt_get_symbol_skeleton</code>,{' '}
        <code>lt_get_token_slice</code>, and <code>lt_find_symbols</code>, while allowing non-source files through
        untouched.
      </p>

      <h2>Inspect Live Session Telemetry & Benchmarks</h2>
      <p>
        Every MCP call appends exact <code>tiktoken o200k_base</code> token savings and KV prefix-cache stability
        signals (<code>schema_hash</code>, <code>prefix_stable</code>, <code>cache_hit_eligible</code>) to{' '}
        <code>.lt/metrics.jsonl</code>:
      </p>
      <CodeBlock
        code={`lt metrics\nlt bench --ab --ab-files 2000\nlt bench --scale`}
        language="bash"
        label="shell"
      />

      <h2>Supported Tree-sitter Languages</h2>
      <p>
        Declarative symbol queries (<code>queries/&lt;lang&gt;/symbols.scm</code>) ship for 10 languages out of the
        box, with an extensible WASM grammar registry designed for long-tail ecosystems.
      </p>
      <table>
        <thead>
          <tr>
            <th>Language</th>
            <th>Extensions</th>
            <th>Extracted Symbols</th>
          </tr>
        </thead>
        <tbody>
          {LANGUAGES.map((lang) => (
            <tr key={lang.language}>
              <td>
                <strong>{lang.language}</strong>
              </td>
              <td>
                <code>{lang.extensions}</code>
              </td>
              <td>{lang.symbols}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

export function CliReferencePage() {
  const [group, setGroup] = useState<'All' | CliCommand['group']>('All');
  const [query, setQuery] = useState('');

  const filtered = useMemo(() => {
    return CLI_COMMANDS.filter((cmd) => {
      if (group !== 'All' && cmd.group !== group) return false;
      if (!query.trim()) return true;
      const q = query.toLowerCase();
      return (
        cmd.name.toLowerCase().includes(q) ||
        cmd.usage.toLowerCase().includes(q) ||
        cmd.summary.toLowerCase().includes(q)
      );
    });
  }, [group, query]);

  const groups: Array<'All' | CliCommand['group']> = ['All', 'Core', 'Workspaces', 'Semantic VCS', 'AI & Telemetry'];

  return (
    <div>
      <div className="prose">
        <h1>CLI Reference (`lt`)</h1>
        <p>
          Complete command reference extracted from <code>crates/lt-cli/src/main.rs</code>. Run{' '}
          <code>lt --help</code> locally for full flag documentation.
        </p>
      </div>

      <div style={{ display: 'flex', flexWrap: 'wrap', gap: 10, alignItems: 'center', margin: '20px 0 22px' }}>
        <div
          style={{
            display: 'flex',
            alignItems: 'center',
            gap: 8,
            flex: '1 1 240px',
            background: 'var(--bg-surface-1)',
            border: '1px solid var(--border-hairline)',
            borderRadius: 8,
            padding: '0 12px',
            height: 36,
          }}
        >
          <Search size={14} style={{ color: 'var(--text-muted)' }} />
          <input
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Filter commands…"
            style={{
              border: 'none',
              background: 'transparent',
              color: 'var(--text-primary)',
              outline: 'none',
              width: '100%',
              fontSize: 13.5,
            }}
          />
        </div>
        <div style={{ display: 'flex', flexWrap: 'wrap', gap: 4 }}>
          {groups.map((g) => (
            <button
              key={g}
              type="button"
              className="header-nav-btn"
              data-active={group === g}
              onClick={() => setGroup(g)}
              style={{ fontSize: 12, padding: '6px 10px' }}
            >
              {g}
            </button>
          ))}
        </div>
      </div>

      <div style={{ display: 'flex', flexDirection: 'column', gap: 12 }}>
        {filtered.map((cmd) => (
          <div key={cmd.name} className="panel" style={{ padding: 18 }}>
            <div style={{ display: 'flex', flexWrap: 'wrap', alignItems: 'center', justifyContent: 'space-between', gap: 8, marginBottom: 8 }}>
              <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                <Terminal size={14} style={{ color: 'var(--accent-text)' }} />
                <code style={{ fontSize: 14, fontWeight: 600, color: 'var(--text-primary)' }}>{cmd.usage}</code>
              </div>
              <span className="chip">{cmd.group}</span>
            </div>
            <p style={{ margin: '0 0 10px', fontSize: 13.5, color: 'var(--text-secondary)', lineHeight: 1.55 }}>
              {cmd.summary}
            </p>
            {cmd.flags && cmd.flags.length > 0 && (
              <div style={{ display: 'flex', flexWrap: 'wrap', gap: 6, marginBottom: 10 }}>
                {cmd.flags.map((f) => (
                  <span key={f} className="chip" style={{ fontSize: 11 }}>
                    {f}
                  </span>
                ))}
              </div>
            )}
            <CodeBlock code={cmd.example} language="bash" label="example" />
          </div>
        ))}
        {filtered.length === 0 && (
          <div className="panel" style={{ padding: 24, textAlign: 'center', color: 'var(--text-muted)', fontSize: 13.5 }}>
            No commands match “{query}”.
          </div>
        )}
      </div>
    </div>
  );
}

export function GlossaryPage({ terms }: { terms: GlossaryTerm[] }) {
  const [query, setQuery] = useState('');

  const filtered = useMemo(() => {
    if (!query.trim()) return terms;
    const q = query.toLowerCase();
    return terms.filter(
      (t) =>
        t.term.toLowerCase().includes(q) ||
        t.definition.toLowerCase().includes(q) ||
        t.avoid.toLowerCase().includes(q)
    );
  }, [terms, query]);

  return (
    <div>
      <div className="prose">
        <h1>Domain Glossary</h1>
        <p>
          Canonical vocabulary sourced directly from <code>GLOSSARY.md</code>. Keep these terms consistent across
          specs, ADRs, CLI output, and agent prompts.
        </p>
      </div>

      <div
        style={{
          display: 'flex',
          alignItems: 'center',
          gap: 8,
          maxWidth: 420,
          background: 'var(--bg-surface-1)',
          border: '1px solid var(--border-hairline)',
          borderRadius: 8,
          padding: '0 12px',
          height: 36,
          margin: '18px 0 22px',
        }}
      >
        <Search size={14} style={{ color: 'var(--text-muted)' }} />
        <input
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          placeholder="Search terms…"
          style={{
            border: 'none',
            background: 'transparent',
            color: 'var(--text-primary)',
            outline: 'none',
            width: '100%',
            fontSize: 13.5,
          }}
        />
      </div>

      <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fit, minmax(290px, 1fr))', gap: 12 }}>
        {filtered.map((item) => (
          <div key={item.id} className="panel" style={{ padding: 16 }}>
            <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginBottom: 6 }}>
              <h3 className="font-display" style={{ margin: 0, fontSize: 15.5, fontWeight: 600 }}>
                {item.term}
              </h3>
            </div>
            <p style={{ margin: '0 0 10px', fontSize: 13.5, color: 'var(--text-secondary)', lineHeight: 1.55 }}>
              {item.definition}
            </p>
            {item.avoid && (
              <div style={{ fontSize: 11.5, color: 'var(--text-muted)' }}>
                <span style={{ fontWeight: 600 }}>Avoid:</span> {item.avoid}
              </div>
            )}
          </div>
        ))}
      </div>
    </div>
  );
}
