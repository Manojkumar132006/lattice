import { FormEvent, useEffect, useState } from "react";
import {
  Activity,
  ArrowLeft,
  Boxes,
  Code2,
  FileCode2,
  GitBranch,
  Search,
  Sparkles,
  Zap
} from "lucide-react";
import {
  api,
  BlastRadiusReport,
  CrossRepoSymbol,
  RepoFilePayload,
  RepoSummary
} from "./api";

type View =
  | { kind: "hub" }
  | { kind: "repo"; repoId: string }
  | { kind: "blast"; symbol: string };

export default function App() {
  const [online, setOnline] = useState<boolean | null>(null);
  const [repos, setRepos] = useState<RepoSummary[]>([]);
  const [view, setView] = useState<View>({ kind: "hub" });
  const [searchQuery, setSearchQuery] = useState("");
  const [searchHits, setSearchHits] = useState<CrossRepoSymbol[] | null>(null);

  // Repo explorer state
  const [treeFiles, setTreeFiles] = useState<string[]>([]);
  const [selectedFile, setSelectedFile] = useState<string | null>(null);
  const [fileData, setFileData] = useState<RepoFilePayload | null>(null);
  const [showSkeleton, setShowSkeleton] = useState(true);

  // Blast radius state
  const [blast, setBlast] = useState<BlastRadiusReport | null>(null);
  const [remoteBody, setRemoteBody] = useState<{ label: string; code: string } | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    api
      .health()
      .then(() => setOnline(true))
      .catch(() => setOnline(false));
    api
      .listRepos()
      .then((res) => setRepos(res.repos))
      .catch((e) => setError(String(e)));
  }, []);

  async function openRepo(repoId: string) {
    setError(null);
    setView({ kind: "repo", repoId });
    setSelectedFile(null);
    setFileData(null);
    try {
      const tree = await api.listTree(repoId);
      setTreeFiles(tree.files);
      if (tree.files.length > 0) {
        const first = tree.files[0];
        setSelectedFile(first);
        const f = await api.getFile(repoId, first);
        setFileData(f);
      }
    } catch (e) {
      setError(String(e));
    }
  }

  async function openFile(repoId: string, path: string) {
    setError(null);
    setSelectedFile(path);
    try {
      const f = await api.getFile(repoId, path);
      setFileData(f);
    } catch (e) {
      setError(String(e));
    }
  }

  async function openBlastRadius(symbol: string) {
    setError(null);
    setRemoteBody(null);
    setView({ kind: "blast", symbol });
    try {
      const report = await api.blastRadius(symbol);
      setBlast(report);
    } catch (e) {
      setError(String(e));
    }
  }

  async function handleSearch(e: FormEvent) {
    e.preventDefault();
    const q = searchQuery.trim();
    if (!q) {
      setSearchHits(null);
      return;
    }
    setError(null);
    try {
      const res = await api.searchSymbols(q);
      setSearchHits(res.symbols);
      setView({ kind: "hub" });
    } catch (err) {
      setError(String(err));
    }
  }

  async function loadBody(sym: CrossRepoSymbol) {
    setError(null);
    try {
      const res = await api.symbolBody(sym);
      setRemoteBody({
        label: `${sym.repo_id} :: ${sym.file_path} (${sym.name})`,
        code: res.body
      });
    } catch (err) {
      setError(String(err));
    }
  }

  return (
    <div className="app-shell">
      <header className="topbar">
        <div
          className="brand"
          onClick={() => {
            setSearchHits(null);
            setView({ kind: "hub" });
          }}
        >
          <Zap size={18} color="#22d3ee" />
          <span>gitpunk</span>
          <span className="brand-badge">context harness</span>
        </div>

        <form className="search-form" onSubmit={handleSearch}>
          <Search size={15} color="#a1a1aa" />
          <input
            className="search-input"
            placeholder="Search symbols across all startup repos..."
            value={searchQuery}
            onChange={(e) => setSearchQuery(e.target.value)}
          />
        </form>

        <div className="status-pill">
          <span className={`dot ${online === false ? "offline" : ""}`} />
          <span>{online === false ? "offline" : online ? "connected" : "connecting"}</span>
        </div>
      </header>

      <main className="main-container">
        {error && (
          <div className="card" style={{ borderColor: "#f87171", marginBottom: 16 }}>
            <strong style={{ color: "#f87171" }}>Error:</strong> {error}
          </div>
        )}

        {view.kind === "hub" && (
          <>
            {searchHits !== null && (
              <div style={{ marginBottom: 28 }}>
                <div className="section-header">
                  <h2 className="section-title">
                    <Sparkles size={17} color="#a855f7" />
                    Cross-Repo Symbol Matches ({searchHits.length})
                  </h2>
                  <button className="btn" onClick={() => setSearchHits(null)}>
                    Clear search
                  </button>
                </div>
                {searchHits.length === 0 ? (
                  <div className="card empty-state">No symbols matched "{searchQuery}".</div>
                ) : (
                  <div className="repo-grid">
                    {searchHits.map((sym) => (
                      <div key={`${sym.repo_id}:${sym.symbol_id}`} className="card">
                        <div style={{ display: "flex", justifyContent: "space-between", gap: 8 }}>
                          <span className="tag">{sym.repo_id}</span>
                          <span className="symbol-kind">{sym.kind}</span>
                        </div>
                        <div className="symbol-name" style={{ marginTop: 8 }}>
                          {sym.name}
                        </div>
                        <div className="symbol-sig">{sym.file_path}</div>
                        <div className="symbol-sig">{sym.signature}</div>
                        <div style={{ display: "flex", gap: 8, marginTop: 12 }}>
                          <button className="btn active" onClick={() => openBlastRadius(sym.name)}>
                            Blast Radius
                          </button>
                          <button className="btn" onClick={() => openRepo(sym.repo_id)}>
                            Open Repo
                          </button>
                        </div>
                      </div>
                    ))}
                  </div>
                )}
              </div>
            )}

            <div className="section-header">
              <h2 className="section-title">
                <Boxes size={18} color="#22d3ee" />
                Startup Repositories ({repos.length})
              </h2>
            </div>

            {repos.length === 0 ? (
              <div className="card empty-state">
                No repositories ingested yet. Push with <code>lt push</code> or{" "}
                <code>git push</code> to populate the Company-Wide Context Graph.
              </div>
            ) : (
              <div className="repo-grid">
                {repos.map((r) => (
                  <div
                    key={r.repo_id}
                    className="card clickable"
                    onClick={() => openRepo(r.repo_id)}
                  >
                    <div className="repo-name">
                      <GitBranch size={14} style={{ marginRight: 6, verticalAlign: "middle" }} />
                      {r.repo_id}
                    </div>
                    <div className="meta-row">
                      <span>{r.symbols_count} exported symbols</span>
                      <span>{r.edges_count} call edges</span>
                    </div>
                  </div>
                ))}
              </div>
            )}
          </>
        )}

        {view.kind === "repo" && (
          <>
            <div className="section-header">
              <h2 className="section-title">
                <button className="btn" onClick={() => setView({ kind: "hub" })}>
                  <ArrowLeft size={14} />
                </button>
                <GitBranch size={17} color="#22d3ee" />
                {view.repoId}
              </h2>
              {fileData?.skeleton && (
                <div className="toggle-group">
                  <button
                    className={`btn ${showSkeleton ? "active" : ""}`}
                    onClick={() => setShowSkeleton(true)}
                  >
                    Symbol Skeleton
                  </button>
                  <button
                    className={`btn ${!showSkeleton ? "active" : ""}`}
                    onClick={() => setShowSkeleton(false)}
                  >
                    Raw File
                  </button>
                </div>
              )}
            </div>

            <div className="explorer-layout">
              <div className="panel">
                <div className="panel-header">
                  <span>Files ({treeFiles.length})</span>
                </div>
                <div className="panel-body">
                  {treeFiles.map((path) => (
                    <button
                      key={path}
                      className={`tree-item ${selectedFile === path ? "active" : ""}`}
                      onClick={() => openFile(view.repoId, path)}
                    >
                      <FileCode2 size={13} />
                      <span>{path}</span>
                    </button>
                  ))}
                </div>
              </div>

              <div className="panel">
                <div className="panel-header">
                  <span>{selectedFile ?? "Select a file"}</span>
                  <span>{fileData?.language ?? ""}</span>
                </div>
                <div className="panel-body" style={{ padding: 0 }}>
                  {fileData ? (
                    <pre className="code-block">
                      {showSkeleton && fileData.skeleton ? fileData.skeleton : fileData.content}
                    </pre>
                  ) : (
                    <div className="empty-state">Select a file to inspect its AST skeleton.</div>
                  )}
                </div>
              </div>

              <div className="panel">
                <div className="panel-header">
                  <span>Symbols ({fileData?.symbols.length ?? 0})</span>
                </div>
                <div className="panel-body">
                  {fileData?.symbols.map((s) => (
                    <button
                      key={`${s.name}:${s.start_line}`}
                      className="symbol-pill"
                      onClick={() => openBlastRadius(s.name)}
                    >
                      <div className="symbol-kind">
                        {s.kind} · L{s.start_line}-{s.end_line}
                      </div>
                      <div className="symbol-name">{s.name}</div>
                      <div className="symbol-sig">{s.signature}</div>
                    </button>
                  ))}
                </div>
              </div>
            </div>
          </>
        )}

        {view.kind === "blast" && (
          <>
            <div className="section-header">
              <h2 className="section-title">
                <button className="btn" onClick={() => setView({ kind: "hub" })}>
                  <ArrowLeft size={14} />
                </button>
                <Activity size={18} color="#a855f7" />
                Cross-Repo Blast Radius: <code>{view.symbol}</code>
              </h2>
            </div>

            {blast && (
              <div style={{ display: "grid", gap: 16 }}>
                <div className="card">
                  <div className="meta-row">
                    <span>Impacted repos: {blast.impacted_repos.join(", ") || "none"}</span>
                    <span>Definitions: {blast.definitions.length}</span>
                    <span>Caller edges: {blast.impacted_edges.length}</span>
                  </div>
                </div>

                <div className="repo-grid">
                  {blast.definitions.map((d) => (
                    <div key={`${d.repo_id}:${d.symbol_id}`} className="card">
                      <span className="tag">{d.repo_id}</span>
                      <div className="symbol-name" style={{ marginTop: 8 }}>
                        {d.name}
                      </div>
                      <div className="symbol-sig">{d.file_path}</div>
                      <div className="symbol-sig">{d.signature}</div>
                      <button
                        className="btn active"
                        style={{ marginTop: 10 }}
                        onClick={() => loadBody(d)}
                      >
                        <Code2 size={12} style={{ marginRight: 6, verticalAlign: "middle" }} />
                        Fetch Body On Demand
                      </button>
                    </div>
                  ))}
                </div>

                {remoteBody && (
                  <div className="panel">
                    <div className="panel-header">
                      <span>{remoteBody.label}</span>
                    </div>
                    <pre className="code-block">{remoteBody.code}</pre>
                  </div>
                )}

                <div className="panel">
                  <div className="panel-header">
                    <span>Downstream Callers ({blast.impacted_edges.length})</span>
                  </div>
                  <div className="panel-body">
                    {blast.impacted_edges.length === 0 ? (
                      <div className="empty-state">No downstream callers recorded.</div>
                    ) : (
                      blast.impacted_edges.map((e, idx) => (
                        <div
                          key={`${e.repo_id}:${e.caller_id}:${idx}`}
                          className="symbol-pill"
                          onClick={() => openBlastRadius(e.caller_name)}
                        >
                          <span className="tag">{e.repo_id}</span>{" "}
                          <span style={{ fontFamily: "var(--mono)", fontSize: 12 }}>
                            {e.caller_file} :: <strong>{e.caller_name}</strong> → {e.callee_name}
                          </span>
                        </div>
                      ))
                    )}
                  </div>
                </div>
              </div>
            )}
          </>
        )}
      </main>
    </div>
  );
}
