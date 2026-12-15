import { useEffect, useState } from 'react';
import { Command } from 'cmdk';
import {
  BookOpen,
  Cpu,
  FileText,
  Gauge,
  Home,
  Layers,
  Search,
  Terminal,
} from 'lucide-react';
import { DocsPayload } from '../types';
import { CLI_COMMANDS } from '../data/siteData';

interface CommandPaletteProps {
  open: boolean;
  onOpenChange: (open: boolean) => void;
  onNavigate: (route: string) => void;
  docs: DocsPayload;
}

export function CommandPalette({ open, onOpenChange, onNavigate, docs }: CommandPaletteProps) {
  const [query, setQuery] = useState('');

  useEffect(() => {
    const down = (e: KeyboardEvent) => {
      if (e.key === 'k' && (e.metaKey || e.ctrlKey)) {
        e.preventDefault();
        onOpenChange(!open);
      } else if (e.key === 'Escape' && open) {
        onOpenChange(false);
      }
    };
    document.addEventListener('keydown', down);
    return () => document.removeEventListener('keydown', down);
  }, [open, onOpenChange]);

  const go = (route: string) => {
    onNavigate(route);
    onOpenChange(false);
    setQuery('');
  };

  if (!open) return null;

  return (
    <div
      className="cmdk-backdrop"
      role="dialog"
      aria-modal="true"
      aria-label="Search documentation"
      onClick={() => onOpenChange(false)}
    >
      <div className="cmdk-dialog" onClick={(e) => e.stopPropagation()}>
        <Command label="Lattice Documentation Search">
          <div style={{ display: 'flex', alignItems: 'center', paddingLeft: 14, borderBottom: '1px solid var(--border-hairline)' }}>
            <Search size={15} style={{ color: 'var(--text-muted)', flexShrink: 0 }} />
            <Command.Input
              className="cmdk-input"
              style={{ borderBottom: 'none' }}
              value={query}
              onValueChange={setQuery}
              placeholder="Search guides, CLI commands, ADRs, research, glossary…"
              autoFocus
            />
          </div>
          <Command.List>
            <Command.Empty>No matching docs found.</Command.Empty>

            <Command.Group heading="Pages">
              <Command.Item onSelect={() => go('/')}>
                <span style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                  <Home size={14} /> Overview
                </span>
                <span className="sidebar-link-meta">/</span>
              </Command.Item>
              <Command.Item onSelect={() => go('/guides/quickstart')}>
                <span style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                  <BookOpen size={14} /> Installation & Quickstart
                </span>
              </Command.Item>
              <Command.Item onSelect={() => go('/guides/workspaces')}>
                <span style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                  <Layers size={14} /> Agent Workspaces & Promotion Gates
                </span>
              </Command.Item>
              <Command.Item onSelect={() => go('/guides/mcp')}>
                <span style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                  <Cpu size={14} /> MCP Server & Languages
                </span>
              </Command.Item>
              <Command.Item onSelect={() => go('/cli')}>
                <span style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                  <Terminal size={14} /> CLI Reference
                </span>
              </Command.Item>
              <Command.Item onSelect={() => go('/benchmarks')}>
                <span style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                  <Gauge size={14} /> Benchmarks & Telemetry
                </span>
              </Command.Item>
              <Command.Item onSelect={() => go('/architecture')}>
                <span style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                  <Layers size={14} /> Architecture & v1 Spec
                </span>
              </Command.Item>
              {docs.releaseDoc && (
                <Command.Item onSelect={() => go('/releases/v0-3-0')}>
                  <span style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                    <FileText size={14} /> v0.3.0 Release Notes
                  </span>
                </Command.Item>
              )}
              {docs.strategyDoc && (
                <Command.Item onSelect={() => go('/strategy')}>
                  <span style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                    <FileText size={14} /> Positioning & Roadmap
                  </span>
                </Command.Item>
              )}
              <Command.Item onSelect={() => go('/glossary')}>
                <span style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                  <FileText size={14} /> Domain Glossary
                </span>
              </Command.Item>
            </Command.Group>

            <Command.Group heading="CLI Commands">
              {CLI_COMMANDS.map((cmd) => (
                <Command.Item key={cmd.name} value={`${cmd.name} ${cmd.summary}`} onSelect={() => go('/cli')}>
                  <span style={{ display: 'flex', alignItems: 'center', gap: 8 }}>
                    <Terminal size={13} style={{ color: 'var(--text-muted)' }} />
                    <code style={{ fontSize: 12 }}>{cmd.name}</code>
                  </span>
                  <span className="sidebar-link-meta">{cmd.group}</span>
                </Command.Item>
              ))}
            </Command.Group>

            <Command.Group heading="Architecture Decision Records">
              {docs.adrs.map((adr) => (
                <Command.Item key={adr.slug} value={`ADR ${adr.number} ${adr.title}`} onSelect={() => go(`/adr/${adr.slug}`)}>
                  <span style={{ display: 'flex', alignItems: 'center', gap: 8, overflow: 'hidden' }}>
                    <span className="sidebar-link-meta">{adr.number}</span>
                    <span style={{ truncate: 'true', overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' } as React.CSSProperties}>
                      {adr.title}
                    </span>
                  </span>
                </Command.Item>
              ))}
            </Command.Group>

            <Command.Group heading="Research Papers">
              {docs.research.map((doc) => (
                <Command.Item key={doc.slug} value={doc.title} onSelect={() => go(`/research/${doc.slug}`)}>
                  <span style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>{doc.title}</span>
                  <span className="sidebar-link-meta">{doc.readingMinutes}m</span>
                </Command.Item>
              ))}
            </Command.Group>

            <Command.Group heading="Glossary">
              {docs.glossaryTerms.map((t) => (
                <Command.Item key={t.id} value={`${t.term} ${t.definition}`} onSelect={() => go('/glossary')}>
                  <span>{t.term}</span>
                  <span className="sidebar-link-meta">term</span>
                </Command.Item>
              ))}
            </Command.Group>
          </Command.List>
        </Command>
      </div>
    </div>
  );
}
