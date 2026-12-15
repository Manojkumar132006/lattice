export interface RepoSummary {
  repo_id: string;
  repo_path: string;
  updated_at: number;
  symbols_count: number;
  edges_count: number;
}

export interface CrossRepoSymbol {
  repo_id: string;
  symbol_id: string;
  name: string;
  kind: string;
  file_path: string;
  signature: string;
  logic_hash: string;
  sig_hash: string;
  start_byte: number;
  end_byte: number;
}

export interface CrossRepoEdge {
  repo_id: string;
  caller_id: string;
  caller_name: string;
  caller_file: string;
  callee_name: string;
}

export interface BlastRadiusReport {
  target_symbol: string;
  definitions: CrossRepoSymbol[];
  impacted_edges: CrossRepoEdge[];
  impacted_repos: string[];
}

export interface FileSymbol {
  name: string;
  kind: string;
  signature: string;
  is_exported: boolean;
  start_line: number;
  end_line: number;
}

export interface RepoFilePayload {
  repo_id: string;
  file_path: string;
  language: string | null;
  content: string;
  skeleton: string | null;
  symbols: FileSymbol[];
}

async function getJson<T>(url: string): Promise<T> {
  const res = await fetch(url);
  if (!res.ok) {
    throw new Error(`HTTP ${res.status}: ${await res.text()}`);
  }
  return res.json() as Promise<T>;
}

export const api = {
  health: () => getJson<{ status: string; service: string }>("/health"),
  listRepos: () => getJson<{ repos: RepoSummary[] }>("/api/v1/repos"),
  listTree: (repoId: string) =>
    getJson<{ repo_id: string; files: string[] }>(
      `/api/v1/repo/tree?repo_id=${encodeURIComponent(repoId)}`
    ),
  getFile: (repoId: string, path: string) =>
    getJson<RepoFilePayload>(
      `/api/v1/repo/file?repo_id=${encodeURIComponent(repoId)}&path=${encodeURIComponent(path)}`
    ),
  searchSymbols: (query: string, repoId?: string) =>
    getJson<{ symbols: CrossRepoSymbol[] }>(
      `/api/v1/symbols?q=${encodeURIComponent(query)}&limit=30${
        repoId ? `&repo=${encodeURIComponent(repoId)}` : ""
      }`
    ),
  blastRadius: (symbol: string) =>
    getJson<BlastRadiusReport>(
      `/api/v1/blast-radius?symbol=${encodeURIComponent(symbol)}&depth=3`
    ),
  symbolBody: (sym: CrossRepoSymbol) =>
    getJson<{ body: string }>(
      `/api/v1/symbol-body?repo_id=${encodeURIComponent(sym.repo_id)}&file_path=${encodeURIComponent(
        sym.file_path
      )}&start_byte=${sym.start_byte}&end_byte=${sym.end_byte}`
    )
};
