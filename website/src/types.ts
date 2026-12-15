export interface Heading {
  level: number;
  text: string;
  id: string;
}

export interface DocPage {
  slug: string;
  file?: string;
  category?: string;
  number?: string;
  title: string;
  readingMinutes: number;
  headings: Heading[];
  content: string;
}

export interface BenchmarkRow {
  group: string;
  files: number;
  symbols: number;
  rawTokens: number;
  skeletonTokens: number;
  reductionPct: number;
  parseTimeMs: number;
}

export interface BenchmarkData {
  rows: BenchmarkRow[];
  total: BenchmarkRow | null;
  statCache: {
    coldMs: number;
    warmMs: number;
    speedup: number;
  };
}

export interface GlossaryTerm {
  term: string;
  id: string;
  definition: string;
  avoid: string;
}

export interface AbBenchmarkSummary {
  files: number;
  symbols: number;
  coldIndexMs: number;
  incrementalReindexMs: number;
  ltWorkspaceCreateMs: number;
  gitWorkspaceCreateMs: number;
  semanticMergeMs: number;
  gitMergeMs: number;
  promotionGateMs: number;
  ltNetTokens: number;
  gitNetTokens: number;
  tokenSavingsPct: number;
  kvPrefixStablePct: number;
  ltConflictPct: number;
  gitConflictPct: number;
  ltPassRatePct: number;
  gitPassRatePct: number;
  scaleIncrementalMs: number;
  scaleCowCloneMs: number;
}

export interface DocsPayload {
  generatedAt: string;
  spec: DocPage;
  benchmarksDoc: DocPage;
  abBenchmarksDoc: DocPage | null;
  abBenchmarks: AbBenchmarkSummary | null;
  strategyDoc: DocPage | null;
  releaseDoc: DocPage | null;
  benchmarks: BenchmarkData;
  glossaryTerms: GlossaryTerm[];
  glossaryDoc: DocPage;
  adrs: DocPage[];
  research: DocPage[];
  readme: string;
}

export interface CliCommand {
  name: string;
  usage: string;
  group: 'Core' | 'Workspaces' | 'Semantic VCS' | 'AI & Telemetry';
  summary: string;
  flags?: string[];
  example: string;
}

export interface CrateInfo {
  name: string;
  path: string;
  layer: 'Core' | 'Engine' | 'Interface';
  summary: string;
  highlights: string[];
}

export interface LanguageSupport {
  language: string;
  extensions: string;
  symbols: string;
}
