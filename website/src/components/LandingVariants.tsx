import { useState } from 'react';
import { motion } from 'motion/react';
import { ArrowRight, Check, Copy, GitBranch, ShieldCheck, Sparkles, Terminal } from 'lucide-react';
import { toast } from 'sonner';
import {
  CARGO_INSTALL,
  CRATES,
  HOMEBREW_INSTALL,
  RAW_SAMPLE_CODE,
  SKELETON_SAMPLE_CODE,
} from '../data/siteData';
import { BenchmarkData } from '../types';
import { CodeBlock } from './CodeBlock';

interface VariantProps {
  benchmarks: BenchmarkData;
  onNavigate: (route: string) => void;
}

const EASE_QUINT = [0.22, 1, 0.36, 1] as const;

function copyCommand(cmd: string) {
  navigator.clipboard
    .writeText(cmd)
    .then(() => toast.success(`Copied: ${cmd}`))
    .catch(() => toast.error('Could not copy command'));
}

/* Variant 1 — Quiet (Linear recipe, default production hero) */
export function QuietLanding({ benchmarks, onNavigate }: VariantProps) {
  const [mode, setMode] = useState<'skeleton' | 'raw'>('skeleton');
  const total = benchmarks.total;

  return (
    <div className="hero-mesh" style={{ paddingBottom: 64 }}>
      <motion.section
        initial={{ opacity: 0, y: 12 }}
        animate={{ opacity: 1, y: 0 }}
        transition={{ duration: 0.42, ease: EASE_QUINT }}
        style={{
          maxWidth: 960,
          margin: '0 auto',
          padding: '56px 20px 36px',
          textAlign: 'center',
          position: 'relative',
        }}
      >
        <div style={{ display: 'inline-flex', alignItems: 'center', gap: 8, marginBottom: 20 }}>
          <span className="chip chip-accent">v0.1.0 · Co-located with .git/</span>
          <span className="chip chip-success">
            -{total ? total.reductionPct.toFixed(1) : '78.2'}% tokens measured
          </span>
        </div>

        <h1
          className="font-display"
          style={{
            fontSize: 'clamp(36px, 5.4vw, 58px)',
            fontWeight: 600,
            lineHeight: 1.06,
            letterSpacing: '-0.03em',
            margin: '0 auto 18px',
            maxWidth: 780,
          }}
        >
          Version control built for coding agents, not raw text lines.
        </h1>

        <p
          style={{
            fontSize: 16.5,
            color: 'var(--text-secondary)',
            maxWidth: 620,
            margin: '0 auto 28px',
            lineHeight: 1.6,
          }}
        >
          Lattice (<code style={{ color: 'var(--accent-text)' }}>lt</code>) cuts LLM context with Tree-sitter
          skeletons, eliminates formatting diff noise, and runs parallel agents in isolated workspaces with
          verified promotion gates.
        </p>

        <div style={{ display: 'flex', flexWrap: 'wrap', justifyContent: 'center', gap: 10, marginBottom: 28 }}>
          <button type="button" className="btn btn-primary" onClick={() => onNavigate('/guides/quickstart')}>
            Get started <ArrowRight size={15} />
          </button>
          <button type="button" className="btn btn-secondary" onClick={() => onNavigate('/cli')}>
            CLI Reference
          </button>
          <button type="button" className="btn btn-secondary" onClick={() => copyCommand(HOMEBREW_INSTALL)}>
            <Terminal size={14} />
            <span className="font-mono" style={{ fontSize: 12 }}>
              {HOMEBREW_INSTALL}
            </span>
          </button>
        </div>

        {/* Interactive Raw vs Skeleton preview */}
        <div className="panel-lg" style={{ textAlign: 'left', overflow: 'hidden', maxWidth: 820, margin: '0 auto' }}>
          <div
            style={{
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'space-between',
              flexWrap: 'wrap',
              gap: 10,
              padding: '12px 16px',
              borderBottom: '1px solid var(--border-hairline)',
              background: 'var(--bg-surface-2)',
            }}
          >
            <div style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
              <span className="font-mono" style={{ fontSize: 12, color: 'var(--text-primary)' }}>
                crates/lt-ast/src/diff.rs
              </span>
              <span className="chip">{mode === 'skeleton' ? 'lt skeleton' : 'raw source'}</span>
            </div>
            <div style={{ display: 'flex', gap: 4 }}>
              <button
                type="button"
                className="header-nav-btn"
                data-active={mode === 'skeleton'}
                onClick={() => setMode('skeleton')}
                style={{ fontSize: 12, padding: '4px 10px' }}
              >
                Skeleton (2 lines)
              </button>
              <button
                type="button"
                className="header-nav-btn"
                data-active={mode === 'raw'}
                onClick={() => setMode('raw')}
                style={{ fontSize: 12, padding: '4px 10px' }}
              >
                Raw Source (32 lines)
              </button>
            </div>
          </div>
          <div style={{ padding: '4px 16px 12px' }}>
            <CodeBlock
              code={mode === 'skeleton' ? SKELETON_SAMPLE_CODE : RAW_SAMPLE_CODE}
              language="rust"
              label={mode === 'skeleton' ? 'symbol skeleton · bodies stripped' : 'full rust source'}
            />
          </div>
        </div>
      </motion.section>

      {/* Feature Pillars */}
      <section
        style={{
          maxWidth: 960,
          margin: '0 auto',
          padding: '16px 20px',
          display: 'grid',
          gridTemplateColumns: 'repeat(auto-fit, minmax(220px, 1fr))',
          gap: 12,
        }}
      >
        {[
          {
            icon: <Sparkles size={16} style={{ color: 'var(--accent-text)' }} />,
            title: 'Token-efficient skeletons',
            body: 'Serves signatures, types, and docstrings via Tree-sitter across 10 languages with zero filler.',
          },
          {
            icon: <GitBranch size={16} style={{ color: 'var(--accent-text)' }} />,
            title: 'Formatting-immune diffs',
            body: 'Dual AST Logic Hashing (sig_hash + body_hash) separates executable changes from formatter churn.',
          },
          {
            icon: <ShieldCheck size={16} style={{ color: 'var(--accent-text)' }} />,
            title: 'Verified promotion gates',
            body: 'Snapshots execute inside ephemeral CoW sandboxes before promoting to protected branches.',
          },
        ].map((item) => (
          <div key={item.title} className="panel" style={{ padding: 18 }}>
            <div style={{ marginBottom: 10 }}>{item.icon}</div>
            <h3 style={{ margin: '0 0 6px', fontSize: 14.5, fontWeight: 600 }}>{item.title}</h3>
            <p style={{ margin: 0, fontSize: 13.5, color: 'var(--text-secondary)', lineHeight: 1.55 }}>{item.body}</p>
          </div>
        ))}
      </section>

      {/* Architecture Crate Grid */}
      <section style={{ maxWidth: 960, margin: '28px auto 0', padding: '0 20px' }}>
        <div style={{ display: 'flex', alignItems: 'baseline', justifyContent: 'space-between', marginBottom: 14 }}>
          <h2 className="font-display" style={{ margin: 0, fontSize: 20, fontWeight: 600 }}>
            Workspace Architecture
          </h2>
          <button
            type="button"
            className="header-nav-btn"
            style={{ fontSize: 12.5, color: 'var(--accent-text)' }}
            onClick={() => onNavigate('/architecture')}
          >
            Read v1 spec →
          </button>
        </div>
        <div
          style={{
            display: 'grid',
            gridTemplateColumns: 'repeat(auto-fit, minmax(260px, 1fr))',
            gap: 10,
          }}
        >
          {CRATES.map((crate) => (
            <div key={crate.name} className="panel" style={{ padding: 16 }}>
              <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginBottom: 6 }}>
                <code style={{ fontSize: 13, fontWeight: 600, color: 'var(--text-primary)' }}>{crate.name}</code>
                <span className="chip" style={{ fontSize: 10 }}>
                  {crate.layer}
                </span>
              </div>
              <p style={{ margin: '0 0 10px', fontSize: 13, color: 'var(--text-secondary)', lineHeight: 1.5 }}>
                {crate.summary}
              </p>
              <div style={{ display: 'flex', flexWrap: 'wrap', gap: 5 }}>
                {crate.highlights.slice(0, 3).map((h) => (
                  <span key={h} style={{ fontSize: 11, color: 'var(--text-muted)', fontFamily: 'JetBrains Mono, monospace' }}>
                    {h}
                  </span>
                ))}
              </div>
            </div>
          ))}
        </div>
      </section>
    </div>
  );
}

/* Variant 2 — Editorial (Asymmetric magazine split + oversized metric anchor) */
export function EditorialLanding({ benchmarks, onNavigate }: VariantProps) {
  const total = benchmarks.total;

  return (
    <div style={{ maxWidth: 1040, margin: '0 auto', padding: '56px 24px 80px' }}>
      <motion.div
        initial={{ opacity: 0, y: 14 }}
        animate={{ opacity: 1, y: 0 }}
        transition={{ duration: 0.45, ease: EASE_QUINT }}
        style={{
          display: 'grid',
          gridTemplateColumns: 'minmax(0, 1.35fr) minmax(260px, 0.9fr)',
          gap: 48,
          alignItems: 'end',
          paddingBottom: 48,
          borderBottom: '1px solid var(--border-hairline)',
        }}
      >
        <div>
          <p style={{ margin: '0 0 16px', fontSize: 12.5, color: 'var(--text-muted)', fontFamily: 'JetBrains Mono, monospace' }}>
            LATTICE · SUPER VCS FOR CODING AGENTS
          </p>
          <h1
            className="font-display"
            style={{
              fontSize: 'clamp(42px, 6vw, 68px)',
              fontWeight: 600,
              lineHeight: 0.98,
              letterSpacing: '-0.035em',
              margin: '0 0 24px',
            }}
          >
            Git tracks lines. Agents think in symbols.
          </h1>
          <p style={{ fontSize: 17, color: 'var(--text-secondary)', maxWidth: 540, lineHeight: 1.65, margin: '0 0 28px' }}>
            Run 10–100+ coding agents concurrently beside your existing <code>.git/</code> repository with
            formatting-immune AST hashing, semantic rebase, and ephemeral Copy-on-Write verification proofs.
          </p>
          <div style={{ display: 'flex', flexWrap: 'wrap', gap: 10 }}>
            <button type="button" className="btn btn-primary" onClick={() => onNavigate('/guides/quickstart')}>
              Read the Quickstart <ArrowRight size={15} />
            </button>
            <button type="button" className="btn btn-secondary" onClick={() => onNavigate('/benchmarks')}>
              Explore Benchmarks
            </button>
          </div>
        </div>

        <div style={{ paddingLeft: 24, borderLeft: '1px solid var(--border-hairline)' }}>
          <div style={{ fontSize: 12, color: 'var(--text-muted)', marginBottom: 8 }}>
            Measured token reduction (o200k_base)
          </div>
          <div
            className="font-display"
            style={{
              fontSize: 'clamp(54px, 7vw, 84px)',
              fontWeight: 600,
              lineHeight: 0.95,
              letterSpacing: '-0.04em',
              color: 'var(--text-primary)',
            }}
          >
            -{total ? total.reductionPct.toFixed(1) : '78.2'}%
          </div>
          <p style={{ fontSize: 13.5, color: 'var(--text-secondary)', marginTop: 14, lineHeight: 1.55 }}>
            {total ? total.rawTokens.toLocaleString() : '54,612'} raw tokens compressed to{' '}
            {total ? total.skeletonTokens.toLocaleString() : '11,927'} skeleton tokens across{' '}
            {total ? total.files : 33} Rust & Formula files.
          </p>
          <div style={{ fontSize: 12, color: 'var(--success)', marginTop: 8, fontFamily: 'JetBrains Mono, monospace' }}>
            Stat Cache: {benchmarks.statCache.coldMs}ms → {benchmarks.statCache.warmMs}ms ({benchmarks.statCache.speedup}x)
          </div>
        </div>
      </motion.div>

      <div
        style={{
          display: 'grid',
          gridTemplateColumns: 'repeat(auto-fit, minmax(260px, 1fr))',
          gap: 32,
          paddingTop: 36,
        }}
      >
        {[
          ['I. Zero migration', '`.lt/` sits co-located alongside `.git/`. Keep GitHub, GitLab, or Bitbucket unchanged.'],
          ['II. Prefix stability', 'Deterministic MCP tool outputs preserve LLM KV caches across long multi-turn sessions.'],
          ['III. First-class conflicts', 'Semantic rebase replays symbol changes and stores conflicts without aborting state.'],
        ].map(([title, body]) => (
          <div key={title}>
            <h3 className="font-display" style={{ margin: '0 0 8px', fontSize: 17, fontWeight: 600 }}>
              {title}
            </h3>
            <p style={{ margin: 0, fontSize: 14, color: 'var(--text-secondary)', lineHeight: 1.65 }}>{body}</p>
          </div>
        ))}
      </div>
    </div>
  );
}

/* Variant 3 — Terminal (Dense command-first builder cockpit) */
export function TerminalLanding({ benchmarks, onNavigate }: VariantProps) {
  const [tab, setTab] = useState<'install' | 'workspace' | 'verify'>('install');
  const [copied, setCopied] = useState(false);

  const tabs = {
    install: {
      title: '1. Install & init',
      cmd: `${HOMEBREW_INSTALL}\n# or from source (Rust 1.80+)\n${CARGO_INSTALL}\n\ncd your-repo && lt init`,
      out: 'Initialized co-located Lattice store in .lt/ (refs/lattice/* ready)',
    },
    workspace: {
      title: '2. Parallel agents',
      cmd: `lt ws create claude\nlt ws create codex --name auth-refactor\nlt ws snapshot claude -m "refactor parser"\nlt diff --ws claude`,
      out: '[MODIFIED LOGIC] crates/lt-ast/src/diff.rs::semantic_diff (Function) [SemVer: Patch]',
    },
    verify: {
      title: '3. Verify & promote',
      cmd: `lt verify auth-refactor --cmd "cargo test --workspace"\nlt ws promote auth-refactor --to main\nlt metrics`,
      out: 'PromotionGate PASS · o200k_base savings logged to .lt/metrics.jsonl',
    },
  };

  const current = tabs[tab];

  return (
    <div style={{ maxWidth: 1020, margin: '0 auto', padding: '40px 20px 80px' }}>
      <motion.div
        initial={{ opacity: 0, y: 10 }}
        animate={{ opacity: 1, y: 0 }}
        transition={{ duration: 0.35, ease: EASE_QUINT }}
        style={{
          display: 'grid',
          gridTemplateColumns: 'minmax(0, 1fr) minmax(0, 1.15fr)',
          gap: 24,
          alignItems: 'start',
        }}
      >
        <div style={{ display: 'flex', flexDirection: 'column', gap: 16 }}>
          <div style={{ display: 'flex', flexWrap: 'wrap', gap: 6 }}>
            <span className="chip chip-accent">lt v0.1.0</span>
            <span className="chip">7 Rust crates</span>
            <span className="chip">10 Tree-sitter languages</span>
          </div>

          <h1
            className="font-display"
            style={{
              fontSize: 'clamp(32px, 4vw, 44px)',
              fontWeight: 600,
              lineHeight: 1.08,
              margin: 0,
            }}
          >
            Lattice (`lt`) command center.
          </h1>

          <p style={{ margin: 0, fontSize: 14.5, color: 'var(--text-secondary)', lineHeight: 1.6 }}>
            Jump straight into semantic diffs, isolated agent workspaces, CoW sandbox verification, and
            live <code>o200k_base</code> telemetry.
          </p>

          <div className="panel" style={{ padding: 14, display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 12 }}>
            <div>
              <div style={{ fontSize: 11, color: 'var(--text-muted)' }}>TOKEN CUT</div>
              <div className="font-mono" style={{ fontSize: 20, fontWeight: 600, color: 'var(--success)' }}>
                -{benchmarks.total ? benchmarks.total.reductionPct.toFixed(1) : '78.2'}%
              </div>
            </div>
            <div>
              <div style={{ fontSize: 11, color: 'var(--text-muted)' }}>STAT CACHE</div>
              <div className="font-mono" style={{ fontSize: 20, fontWeight: 600, color: 'var(--accent-text)' }}>
                {benchmarks.statCache.speedup}x
              </div>
            </div>
          </div>

          <div style={{ display: 'flex', flexWrap: 'wrap', gap: 8 }}>
            <button type="button" className="btn btn-primary" onClick={() => onNavigate('/cli')}>
              All 19 CLI commands <ArrowRight size={14} />
            </button>
            <button type="button" className="btn btn-secondary" onClick={() => onNavigate('/guides/mcp')}>
              MCP setup
            </button>
          </div>
        </div>

        <div className="panel-lg" style={{ overflow: 'hidden' }}>
          <div
            style={{
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'space-between',
              padding: '8px 10px',
              borderBottom: '1px solid var(--border-hairline)',
              background: 'var(--bg-surface-2)',
              gap: 6,
            }}
          >
            <div style={{ display: 'flex', gap: 4 }}>
              {(Object.keys(tabs) as Array<keyof typeof tabs>).map((k) => (
                <button
                  key={k}
                  type="button"
                  className="header-nav-btn"
                  data-active={tab === k}
                  onClick={() => setTab(k)}
                  style={{ fontSize: 11.5, padding: '4px 9px' }}
                >
                  {tabs[k].title}
                </button>
              ))}
            </div>
            <button
              type="button"
              className="code-copy-btn"
              onClick={() => {
                copyCommand(current.cmd);
                setCopied(true);
                window.setTimeout(() => setCopied(false), 1400);
              }}
            >
              {copied ? <Check size={12} /> : <Copy size={12} />}
              Copy
            </button>
          </div>
          <div style={{ padding: 14 }}>
            <CodeBlock code={current.cmd} language="bash" label="shell" />
            <div
              className="font-mono"
              style={{
                marginTop: 10,
                padding: '10px 12px',
                borderRadius: 8,
                background: 'var(--bg-surface-2)',
                border: '1px solid var(--border-hairline)',
                fontSize: 12,
                color: 'var(--success)',
              }}
            >
              → {current.out}
            </div>
          </div>
        </div>
      </motion.div>
    </div>
  );
}
