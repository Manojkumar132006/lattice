import { useState } from 'react';
import { motion } from 'motion/react';
import { ArrowRight, Terminal } from 'lucide-react';
import { toast } from 'sonner';
import {
  CRATES,
  HOMEBREW_INSTALL,
  RAW_SAMPLE_CODE,
  SKELETON_SAMPLE_CODE,
} from '../data/siteData';
import { BenchmarkData } from '../types';
import { CodeBlock } from './CodeBlock';

interface LandingPageProps {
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

const WINDOWS_INSTALL = 'irm https://raw.githubusercontent.com/Manojkumar132006/lattice/main/install.ps1 | iex';

export function LandingPage({ benchmarks, onNavigate }: LandingPageProps) {
  const [mode, setMode] = useState<'skeleton' | 'raw'>('skeleton');
  const [os, setOs] = useState<'macos' | 'windows' | 'linux'>('macos');
  const total = benchmarks.total;
  const activeInstallCmd = os === 'windows' ? WINDOWS_INSTALL : HOMEBREW_INSTALL;

  return (
    <div style={{ maxWidth: 1040, margin: '0 auto', padding: '56px 24px 64px' }}>
      {/* Editorial Asymmetric Hero */}
      <motion.section
        initial={{ opacity: 0, y: 14 }}
        animate={{ opacity: 1, y: 0 }}
        transition={{ duration: 0.45, ease: EASE_QUINT }}
        className="editorial-hero"
        style={{
          paddingBottom: 48,
          borderBottom: '1px solid var(--border-hairline)',
        }}
      >
        <div className="editorial-hero-left">
          <p
            style={{
              margin: '0 0 14px',
              fontSize: 12,
              color: 'var(--text-muted)',
              fontFamily: 'JetBrains Mono, monospace',
              letterSpacing: '0.03em',
            }}
          >
            LATTICE · SUPER VCS FOR CODING AGENTS
          </p>
          <h1
            className="font-display"
            style={{
              fontSize: 'clamp(40px, 5.4vw, 62px)',
              fontWeight: 600,
              lineHeight: 1.04,
              letterSpacing: '-0.035em',
              margin: '0 0 20px',
              maxWidth: 560,
            }}
          >
            Git tracks lines. Agents think in symbols.
          </h1>
          <p
            style={{
              fontSize: 16.5,
              color: 'var(--text-secondary)',
              maxWidth: 520,
              lineHeight: 1.6,
              margin: '0 0 24px',
            }}
          >
            Run 10–100+ coding agents concurrently beside your existing <code>.git/</code> repository with
            formatting-immune AST hashing, semantic rebase, and ephemeral Copy-on-Write verification proofs.
          </p>
          <div style={{ display: 'flex', flexWrap: 'wrap', gap: 10, marginBottom: 14 }}>
            <button type="button" className="btn btn-primary" onClick={() => onNavigate('/guides/quickstart')}>
              Read the Quickstart <ArrowRight size={15} />
            </button>
            <button type="button" className="btn btn-secondary" onClick={() => onNavigate('/benchmarks')}>
              Explore Benchmarks
            </button>
          </div>
          <div style={{ display: 'flex', flexWrap: 'wrap', gap: 6, marginBottom: 8 }}>
            {(
              [
                ['macos', 'macOS'],
                ['windows', 'Windows'],
                ['linux', 'Linux'],
              ] as const
            ).map(([key, label]) => (
              <button
                key={key}
                type="button"
                className={os === key ? 'btn btn-primary' : 'btn btn-secondary'}
                style={{ padding: '4px 10px', fontSize: 12 }}
                onClick={() => setOs(key)}
              >
                {label}
              </button>
            ))}
          </div>
          <div>
            <button type="button" className="install-chip" onClick={() => copyCommand(activeInstallCmd)} title="Click to copy">
              <Terminal size={13} style={{ flexShrink: 0, color: 'var(--accent-text)' }} />
              <span style={{ overflow: 'hidden', textOverflow: 'ellipsis' }}>{activeInstallCmd}</span>
            </button>
          </div>
        </div>

        <div className="editorial-metric">
          <div style={{ fontSize: 12, color: 'var(--text-muted)', marginBottom: 10 }}>
            Measured token reduction (o200k_base)
          </div>
          <div
            className="font-display"
            style={{
              fontSize: 'clamp(56px, 6.5vw, 82px)',
              fontWeight: 600,
              lineHeight: 0.96,
              letterSpacing: '-0.04em',
              color: 'var(--text-primary)',
              fontVariantNumeric: 'tabular-nums',
            }}
          >
            -{total ? total.reductionPct.toFixed(1) : '78.2'}%
          </div>
          <p style={{ fontSize: 14, color: 'var(--text-secondary)', margin: '16px 0 0', lineHeight: 1.6, maxWidth: 300 }}>
            {total ? total.rawTokens.toLocaleString() : '54,612'} raw tokens compressed to{' '}
            {total ? total.skeletonTokens.toLocaleString() : '11,927'} skeleton tokens across{' '}
            {total ? total.files : 33} Rust &amp; Formula files.
          </p>
          <div style={{ fontSize: 12, color: 'var(--success)', marginTop: 12, fontFamily: 'JetBrains Mono, monospace' }}>
            Stat Cache: {benchmarks.statCache.coldMs}ms → {benchmarks.statCache.warmMs}ms ({benchmarks.statCache.speedup}x)
          </div>
        </div>
      </motion.section>

      {/* Three Pillars */}
      <section
        style={{
          display: 'grid',
          gridTemplateColumns: 'repeat(auto-fit, minmax(260px, 1fr))',
          gap: 32,
          padding: '36px 0 44px',
          borderBottom: '1px solid var(--border-hairline)',
        }}
      >
        {[
          ['I. Zero migration', '.lt/ sits co-located alongside .git/. Keep GitHub, GitLab, or Bitbucket unchanged.'],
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
      </section>

      {/* Interactive Raw vs Skeleton Demo */}
      <section style={{ padding: '40px 0 28px' }}>
        <div className="panel-lg" style={{ textAlign: 'left', overflow: 'hidden' }}>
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
          <div style={{ padding: '12px 16px 14px' }}>
            <div
              style={{
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'space-between',
                gap: 12,
                marginBottom: 8,
                fontSize: 12,
              }}
            >
              <span style={{ color: 'var(--text-secondary)' }}>
                {mode === 'skeleton'
                  ? 'Serving signatures & types only — function bodies stripped'
                  : 'Sending full implementation bodies every turn'}
              </span>
              <span
                className="font-mono"
                style={{
                  color: mode === 'skeleton' ? 'var(--success)' : 'var(--text-muted)',
                  flexShrink: 0,
                  fontWeight: 500,
                }}
              >
                {mode === 'skeleton' ? '2 lines · ~94% smaller' : '32 lines · baseline'}
              </span>
            </div>
            <div className="token-meter-track" style={{ marginBottom: 12 }}>
              <div
                className="token-meter-fill"
                style={{
                  width: mode === 'skeleton' ? '6%' : '100%',
                  backgroundColor: mode === 'skeleton' ? 'var(--success)' : '#4b5563',
                }}
              />
            </div>
            <CodeBlock
              code={mode === 'skeleton' ? SKELETON_SAMPLE_CODE : RAW_SAMPLE_CODE}
              language="rust"
              label={mode === 'skeleton' ? 'symbol skeleton · bodies stripped' : 'full rust source'}
            />
          </div>
        </div>
      </section>

      {/* Architecture Crate Grid */}
      <section style={{ paddingTop: 20 }}>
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

      {/* Explore Docs */}
      <section style={{ paddingTop: 32 }}>
        <h2 className="font-display" style={{ margin: '0 0 14px', fontSize: 20, fontWeight: 600 }}>
          Explore the Documentation
        </h2>
        <div
          style={{
            display: 'grid',
            gridTemplateColumns: 'repeat(auto-fit, minmax(220px, 1fr))',
            gap: 10,
          }}
        >
          {[
            { route: '/guides/quickstart', title: 'Installation & Quickstart', desc: 'Homebrew, Cargo, lt init, and your first skeleton.' },
            { route: '/guides/workspaces', title: 'Workspaces & Gates', desc: 'Parallel agents, Operation Log, and CoW sandboxes.' },
            { route: '/guides/mcp', title: 'MCP & Languages', desc: 'Connect coding agents with .mcp.json across 10 languages.' },
            { route: '/cli', title: 'CLI Reference', desc: 'All 19 lt and lt ws commands with flags and examples.' },
            { route: '/architecture', title: 'Architecture & Spec', desc: 'Two-tier design, Token Trees, and v1 engineering spec.' },
            { route: '/glossary', title: 'Domain Glossary', desc: 'Canonical vocabulary for humans and coding agents.' },
          ].map((item) => (
            <button
              key={item.route}
              type="button"
              className="panel"
              onClick={() => onNavigate(item.route)}
              style={{
                padding: 16,
                textAlign: 'left',
                cursor: 'pointer',
                transition: 'border-color 150ms ease-out, background 150ms ease-out',
              }}
            >
              <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginBottom: 6 }}>
                <span style={{ fontSize: 13.5, fontWeight: 600, color: 'var(--text-primary)' }}>{item.title}</span>
                <ArrowRight size={13} style={{ color: 'var(--text-muted)' }} />
              </div>
              <p style={{ margin: 0, fontSize: 12.5, color: 'var(--text-secondary)', lineHeight: 1.5 }}>{item.desc}</p>
            </button>
          ))}
        </div>
      </section>
    </div>
  );
}
