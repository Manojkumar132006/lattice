import { useEffect, useMemo, useState } from 'react';
import { useTheme } from 'next-themes';
import { Toaster } from 'sonner';
import {
  ChevronLeft,
  ChevronRight,
  Github,
  Menu,
  Moon,
  Search,
  Sun,
  X,
} from 'lucide-react';
import contentJson from './generated/content.json';
import { DocsPayload, Heading } from './types';
import { CLI_COMMANDS, REPO_URL } from './data/siteData';
import { CommandPalette } from './components/CommandPalette';
import { MarkdownView } from './components/MarkdownView';
import { BenchmarkCharts } from './components/BenchmarkCharts';
import {
  CliReferencePage,
  GlossaryPage,
  McpGuide,
  QuickstartGuide,
  WorkspacesGuide,
} from './components/DocsPages';
import { LandingPage } from './components/LandingPage';

const docs = contentJson as DocsPayload;

interface OrderedRoute {
  route: string;
  title: string;
  section: string;
}

const ORDERED_ROUTES: OrderedRoute[] = [
  { route: '/guides/quickstart', title: 'Installation & Quickstart', section: 'Guides' },
  { route: '/guides/workspaces', title: 'Workspaces & Gates', section: 'Guides' },
  { route: '/guides/mcp', title: 'MCP & Languages', section: 'Guides' },
  { route: '/cli', title: 'CLI Reference', section: 'Reference' },
  { route: '/benchmarks', title: 'Benchmarks', section: 'Reference' },
  { route: '/architecture', title: 'Architecture & v1 Spec', section: 'Reference' },
  ...(docs.releaseDoc ? [{ route: '/releases/v0-3-0', title: 'v0.3.0 Release Notes', section: 'Reference' }] : []),
  ...(docs.strategyDoc ? [{ route: '/strategy', title: 'Positioning & Roadmap', section: 'Reference' }] : []),
  { route: '/glossary', title: 'Domain Glossary', section: 'Reference' },
  ...docs.adrs.map((adr) => ({
    route: `/adr/${adr.slug}`,
    title: `ADR ${adr.number}: ${adr.title.replace(/^ADR[\s-]?\d+[:\s—-]*/i, '')}`,
    section: 'ADRs',
  })),
  ...docs.research.map((res) => ({
    route: `/research/${res.slug}`,
    title: res.title,
    section: 'Research',
  })),
];

function getHashRoute(): string {
  const raw = window.location.hash.replace(/^#/, '');
  if (!raw || raw === '') return '/';
  return raw.startsWith('/') ? raw : `/${raw}`;
}

export default function App() {
  const [route, setRoute] = useState<string>(() => getHashRoute());
  const [searchOpen, setSearchOpen] = useState(false);
  const [mobileNavOpen, setMobileNavOpen] = useState(false);
  const { resolvedTheme, setTheme } = useTheme();
  const [mounted, setMounted] = useState(false);
  const [latestVersion, setLatestVersion] = useState('v0.3.0');

  useEffect(() => {
    setMounted(true);
    let cancelled = false;
    fetch('https://api.github.com/repos/Manojkumar132006/lattice/releases/latest')
      .then((res) => (res.ok ? res.json() : null))
      .then((data) => {
        if (!cancelled && data && typeof data.tag_name === 'string') {
          setLatestVersion(data.tag_name);
        }
      })
      .catch(() => {
        // Keep fallback version when offline or rate-limited
      });
    return () => {
      cancelled = true;
    };
  }, []);

  useEffect(() => {
    const onHashChange = () => {
      setRoute(getHashRoute());
      setMobileNavOpen(false);
      window.scrollTo({ top: 0, behavior: 'auto' });
    };
    window.addEventListener('hashchange', onHashChange);
    return () => window.removeEventListener('hashchange', onHashChange);
  }, []);

  const navigate = (next: string) => {
    window.location.hash = next;
    setRoute(next);
    setMobileNavOpen(false);
    window.scrollTo({ top: 0, behavior: 'auto' });
  };

  const isLanding = route === '/';

  const activeDoc = useMemo(() => {
    if (route === '/architecture') return docs.spec;
    if (route === '/releases/v0-3-0') return docs.releaseDoc;
    if (route === '/strategy') return docs.strategyDoc;
    if (route.startsWith('/adr/')) {
      const slug = route.replace('/adr/', '');
      return docs.adrs.find((a) => a.slug === slug) || null;
    }
    if (route.startsWith('/research/')) {
      const slug = route.replace('/research/', '');
      return docs.research.find((r) => r.slug === slug) || null;
    }
    if (route === '/benchmarks') return docs.benchmarksDoc;
    return null;
  }, [route]);

  const tocHeadings: Heading[] = useMemo(() => {
    if (activeDoc) return activeDoc.headings.slice(0, 18);
    return [];
  }, [activeDoc]);

  const [activeHeadingId, setActiveHeadingId] = useState<string>('');

  useEffect(() => {
    if (tocHeadings.length === 0) {
      setActiveHeadingId('');
      return;
    }
    const ids = tocHeadings.map((h) => h.id);
    const elements = ids
      .map((id) => document.getElementById(id))
      .filter((el): el is HTMLElement => Boolean(el));
    if (elements.length === 0) return;

    const observer = new IntersectionObserver(
      (entries) => {
        const visible = entries.filter((e) => e.isIntersecting);
        if (visible.length > 0) {
          setActiveHeadingId(visible[0].target.id);
        }
      },
      { rootMargin: '-80px 0px -65% 0px', threshold: 0 }
    );
    elements.forEach((el) => observer.observe(el));
    setActiveHeadingId(elements[0].id);
    return () => observer.disconnect();
  }, [route, tocHeadings]);

  const orderedIndex = ORDERED_ROUTES.findIndex((r) => r.route === route);
  const currentMeta = orderedIndex >= 0 ? ORDERED_ROUTES[orderedIndex] : null;
  const prevRoute = orderedIndex > 0 ? ORDERED_ROUTES[orderedIndex - 1] : null;
  const nextRoute = orderedIndex >= 0 && orderedIndex < ORDERED_ROUTES.length - 1 ? ORDERED_ROUTES[orderedIndex + 1] : null;

  const sidebarContent = (
    <nav aria-label="Documentation navigation">
      <div className="sidebar-group">
        <div className="sidebar-group-title">Getting Started</div>
        <button type="button" className="sidebar-link" data-active={route === '/'} onClick={() => navigate('/')}>
          Overview
        </button>
        <button
          type="button"
          className="sidebar-link"
          data-active={route === '/guides/quickstart'}
          onClick={() => navigate('/guides/quickstart')}
        >
          Installation & Quickstart
        </button>
        <button
          type="button"
          className="sidebar-link"
          data-active={route === '/guides/workspaces'}
          onClick={() => navigate('/guides/workspaces')}
        >
          Workspaces & Gates
        </button>
        <button
          type="button"
          className="sidebar-link"
          data-active={route === '/guides/mcp'}
          onClick={() => navigate('/guides/mcp')}
        >
          MCP & Languages
        </button>
      </div>

      <div className="sidebar-group">
        <div className="sidebar-group-title">Reference</div>
        <button type="button" className="sidebar-link" data-active={route === '/cli'} onClick={() => navigate('/cli')}>
          CLI Reference
          <span className="sidebar-link-meta">{CLI_COMMANDS.length}</span>
        </button>
        <button
          type="button"
          className="sidebar-link"
          data-active={route === '/benchmarks'}
          onClick={() => navigate('/benchmarks')}
        >
          Benchmarks
          <span className="sidebar-link-meta">
            -{docs.benchmarks.total ? docs.benchmarks.total.reductionPct : 76.8}%
          </span>
        </button>
        <button
          type="button"
          className="sidebar-link"
          data-active={route === '/architecture'}
          onClick={() => navigate('/architecture')}
        >
          Architecture & v1 Spec
        </button>
        {docs.releaseDoc && (
          <button
            type="button"
            className="sidebar-link"
            data-active={route === '/releases/v0-3-0'}
            onClick={() => navigate('/releases/v0-3-0')}
          >
            v0.3.0 Release Notes
            <span className="sidebar-link-meta">new</span>
          </button>
        )}
        {docs.strategyDoc && (
          <button
            type="button"
            className="sidebar-link"
            data-active={route === '/strategy'}
            onClick={() => navigate('/strategy')}
          >
            Positioning & Roadmap
          </button>
        )}
        <button
          type="button"
          className="sidebar-link"
          data-active={route === '/glossary'}
          onClick={() => navigate('/glossary')}
        >
          Glossary
          <span className="sidebar-link-meta">{docs.glossaryTerms.length}</span>
        </button>
      </div>

      <div className="sidebar-group">
        <div className="sidebar-group-title">Architecture Decisions ({docs.adrs.length})</div>
        {docs.adrs.map((adr) => (
          <button
            key={adr.slug}
            type="button"
            className="sidebar-link"
            data-active={route === `/adr/${adr.slug}`}
            onClick={() => navigate(`/adr/${adr.slug}`)}
            title={adr.title}
          >
            <span style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
              {adr.title.replace(/^ADR[\s-]?\d+[:\s—-]*/i, '')}
            </span>
            <span className="sidebar-link-meta">{adr.number}</span>
          </button>
        ))}
      </div>

      <div className="sidebar-group">
        <div className="sidebar-group-title">Research ({docs.research.length})</div>
        {docs.research.map((res) => (
          <button
            key={res.slug}
            type="button"
            className="sidebar-link"
            data-active={route === `/research/${res.slug}`}
            onClick={() => navigate(`/research/${res.slug}`)}
            title={res.title}
          >
            <span style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>{res.title}</span>
            <span className="sidebar-link-meta">{res.readingMinutes}m</span>
          </button>
        ))}
      </div>

    </nav>
  );

  const renderMainContent = () => {
    if (route === '/guides/quickstart') return <QuickstartGuide />;
    if (route === '/guides/workspaces') return <WorkspacesGuide />;
    if (route === '/guides/mcp') return <McpGuide />;
    if (route === '/cli') return <CliReferencePage />;
    if (route === '/glossary') return <GlossaryPage terms={docs.glossaryTerms} />;
    if (route === '/benchmarks') {
      return (
        <div style={{ display: 'flex', flexDirection: 'column', gap: 28 }}>
          <div className="prose">
            <h1>Benchmarks & Telemetry</h1>
            <p>
              Real BPE token savings measured with <code>tiktoken o200k_base</code> directly against the Lattice
              repository on every push to <code>main</code>.
            </p>
          </div>
          <BenchmarkCharts data={docs.benchmarks} ab={docs.abBenchmarks} />
          <MarkdownView content={docs.benchmarksDoc.content} onNavigate={navigate} />
          {docs.abBenchmarksDoc && (
            <MarkdownView content={docs.abBenchmarksDoc.content} onNavigate={navigate} />
          )}
        </div>
      );
    }
    if (activeDoc) {
      return (
        <div>
          <div style={{ display: 'flex', flexWrap: 'wrap', gap: 8, marginBottom: 18 }}>
            {activeDoc.category && <span className="chip chip-accent">{activeDoc.category.toUpperCase()}</span>}
            {activeDoc.number && <span className="chip">#{activeDoc.number}</span>}
            <span className="chip">{activeDoc.readingMinutes} min read</span>
          </div>
          <MarkdownView content={activeDoc.content} onNavigate={navigate} />
        </div>
      );
    }
    return <QuickstartGuide />;
  };

  return (
    <>
      <Toaster position="bottom-right" richColors theme={resolvedTheme === 'light' ? 'light' : 'dark'} />
      <CommandPalette open={searchOpen} onOpenChange={setSearchOpen} onNavigate={navigate} docs={docs} />

      <header className="site-header">
        <div className="header-inner">
          <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
            <button
              type="button"
              className="icon-btn mobile-menu-btn"
              aria-label="Open navigation"
              onClick={() => setMobileNavOpen(true)}
            >
              <Menu size={16} />
            </button>
            <a
              href="#/"
              className="brand-link"
              onClick={(e) => {
                e.preventDefault();
                navigate('/');
              }}
            >
              <img src="./lattice-logo.png" alt="Lattice" width={24} height={24} style={{ borderRadius: 5 }} />
              <span>Lattice</span>
              <span className="brand-badge">lt {latestVersion}</span>
            </a>
          </div>

          <nav className="header-nav" aria-label="Primary">
            <button
              type="button"
              className="header-nav-btn"
              data-active={route.startsWith('/guides')}
              onClick={() => navigate('/guides/quickstart')}
            >
              Guides
            </button>
            <button type="button" className="header-nav-btn" data-active={route === '/cli'} onClick={() => navigate('/cli')}>
              CLI
            </button>
            <button
              type="button"
              className="header-nav-btn"
              data-active={route === '/benchmarks'}
              onClick={() => navigate('/benchmarks')}
            >
              Benchmarks
            </button>
            <button
              type="button"
              className="header-nav-btn"
              data-active={route === '/architecture' || route.startsWith('/adr/')}
              onClick={() => navigate('/architecture')}
            >
              Architecture
            </button>
          </nav>

          <div className="header-actions">
            <button type="button" className="search-trigger" onClick={() => setSearchOpen(true)} aria-label="Search docs">
              <Search size={13} />
              <span className="search-label">Search docs…</span>
              <span className="kbd-chip">⌘K</span>
            </button>
            {mounted && (
              <button
                type="button"
                className="icon-btn"
                aria-label="Toggle theme"
                onClick={() => setTheme(resolvedTheme === 'light' ? 'dark' : 'light')}
              >
                {resolvedTheme === 'light' ? <Moon size={15} /> : <Sun size={15} />}
              </button>
            )}
            <a className="icon-btn" href={REPO_URL} target="_blank" rel="noreferrer" aria-label="GitHub repository">
              <Github size={15} />
            </a>
          </div>
        </div>
      </header>

      {/* Mobile Navigation Drawer */}
      {mobileNavOpen && (
        <>
          <div className="mobile-drawer-overlay" onClick={() => setMobileNavOpen(false)} />
          <aside className="mobile-drawer" aria-label="Mobile navigation">
            <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', marginBottom: 14, padding: '0 6px' }}>
              <span style={{ fontWeight: 600, fontSize: 14 }}>Lattice Docs</span>
              <button type="button" className="icon-btn" aria-label="Close navigation" onClick={() => setMobileNavOpen(false)}>
                <X size={15} />
              </button>
            </div>
            {sidebarContent}
          </aside>
        </>
      )}

      {isLanding ? (
        <main>
          <LandingPage benchmarks={docs.benchmarks} onNavigate={navigate} />
          <section style={{ maxWidth: 1040, margin: '0 auto', padding: '0 24px 72px' }}>
            <BenchmarkCharts data={docs.benchmarks} />
          </section>
        </main>
      ) : (
        <div className={`docs-shell ${tocHeadings.length === 0 ? 'no-toc' : ''}`}>
          <aside className="docs-sidebar">{sidebarContent}</aside>
          <main className="docs-main">
            <article className="docs-article">
              {currentMeta && (
                <nav className="doc-breadcrumb" aria-label="Breadcrumb">
                  <button type="button" onClick={() => navigate('/')}>Docs</button>
                  <span>/</span>
                  <span>{currentMeta.section}</span>
                  <span>/</span>
                  <span style={{ color: 'var(--text-secondary)' }}>{currentMeta.title}</span>
                </nav>
              )}
              {renderMainContent()}
              {(prevRoute || nextRoute) && (
                <nav className="doc-pager" aria-label="Page pagination">
                  {prevRoute ? (
                    <button type="button" className="doc-pager-btn" onClick={() => navigate(prevRoute.route)}>
                      <span className="doc-pager-label">
                        <ChevronLeft size={13} /> Previous
                      </span>
                      <span className="doc-pager-title">{prevRoute.title}</span>
                    </button>
                  ) : (
                    <div />
                  )}
                  {nextRoute ? (
                    <button type="button" className="doc-pager-btn next" onClick={() => navigate(nextRoute.route)}>
                      <span className="doc-pager-label">
                        Next <ChevronRight size={13} />
                      </span>
                      <span className="doc-pager-title">{nextRoute.title}</span>
                    </button>
                  ) : (
                    <div />
                  )}
                </nav>
              )}
            </article>
          </main>
          {tocHeadings.length > 0 && (
            <aside className="docs-toc" aria-label="On this page">
              <p className="toc-title">On this page</p>
              {tocHeadings.map((h) => (
                <a
                  key={`${h.id}-${h.level}`}
                  href={`#${h.id}`}
                  className={`toc-link level-${h.level}`}
                  data-active={activeHeadingId === h.id ? 'true' : undefined}
                  onClick={(e) => {
                    e.preventDefault();
                    setActiveHeadingId(h.id);
                    const el = document.getElementById(h.id);
                    if (el) {
                      const top = el.getBoundingClientRect().top + window.scrollY - 76;
                      window.scrollTo({ top, behavior: 'smooth' });
                    }
                  }}
                >
                  {h.text}
                </a>
              ))}
            </aside>
          )}
        </div>
      )}

      <footer
        style={{
          borderTop: '1px solid var(--border-hairline)',
          padding: '24px 20px',
          fontSize: 12.5,
          color: 'var(--text-muted)',
        }}
      >
        <div
          style={{
            maxWidth: 1440,
            margin: '0 auto',
            display: 'flex',
            flexWrap: 'wrap',
            justifyContent: 'space-between',
            alignItems: 'center',
            gap: 12,
          }}
        >
          <span>Lattice (lt) · Dual-licensed Apache-2.0 OR MIT</span>
          <div style={{ display: 'flex', gap: 16 }}>
            <a href="#/glossary" onClick={(e) => { e.preventDefault(); navigate('/glossary'); }}>
              Glossary
            </a>
            <a href="#/architecture" onClick={(e) => { e.preventDefault(); navigate('/architecture'); }}>
              Spec
            </a>
            <a href={REPO_URL} target="_blank" rel="noreferrer">
              GitHub
            </a>
          </div>
        </div>
      </footer>
    </>
  );
}
