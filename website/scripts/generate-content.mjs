import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const WEBSITE_DIR = path.resolve(__dirname, '..');
const REPO_ROOT = process.env.DOCS_SOURCE_ROOT
  ? path.resolve(WEBSITE_DIR, process.env.DOCS_SOURCE_ROOT)
  : path.resolve(WEBSITE_DIR, '..');
const OUT_DIR = path.join(WEBSITE_DIR, 'src', 'generated');

fs.mkdirSync(OUT_DIR, { recursive: true });

function readText(relPath) {
  return fs.readFileSync(path.join(REPO_ROOT, relPath), 'utf8');
}

function extractTitle(md, fallback) {
  const m = md.match(/^#\s+(.+)$/m);
  return m ? m[1].trim().replace(/`/g, '') : fallback;
}

function estimateReadingMinutes(md) {
  const words = md.replace(/```[\s\S]*?```/g, ' ').split(/\s+/).filter(Boolean).length;
  return Math.max(1, Math.round(words / 220));
}

function slugify(name) {
  return name.replace(/\.md$/i, '').toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '');
}

function extractHeadings(md) {
  const cleaned = md.replace(/```[\s\S]*?```/g, '');
  const headings = [];
  for (const line of cleaned.split('\n')) {
    const m = line.match(/^(#{2,3})\s+(.+)$/);
    if (m) {
      const level = m[1].length;
      const text = m[2].trim().replace(/`/g, '').replace(/\*\*/g, '');
      const id = text
        .toLowerCase()
        .replace(/[^\w\s-]/g, '')
        .trim()
        .replace(/\s+/g, '-');
      headings.push({ level, text, id });
    }
  }
  return headings;
}

function parseBenchmarks(md) {
  const blockMatch = md.match(/<!-- LATTICE_METRICS_START -->([\s\S]*?)<!-- LATTICE_METRICS_END -->/);
  const block = blockMatch ? blockMatch[1] : md;
  const rows = [];
  let total = null;

  for (const line of block.split('\n')) {
    const trimmed = line.trim();
    if (!trimmed.startsWith('|')) continue;
    const cols = trimmed.split('|').slice(1, -1).map((c) => c.trim());
    if (cols.length < 7) continue;
    if (cols[0].includes('Crate') || cols[0].startsWith('---')) continue;

    const cleanNum = (s) => Number(s.replace(/[^0-9.\-]/g, ''));
    const entry = {
      group: cols[0].replace(/[`*]/g, ''),
      files: cleanNum(cols[1]),
      symbols: cleanNum(cols[2]),
      rawTokens: cleanNum(cols[3]),
      skeletonTokens: cleanNum(cols[4]),
      reductionPct: Math.abs(cleanNum(cols[5])),
      parseTimeMs: cleanNum(cols[6]),
    };

    if (entry.group.toLowerCase() === 'total') {
      total = entry;
    } else {
      rows.push(entry);
    }
  }

  const statMatch = block.match(/cold\s+`([\d.]+)\s*ms`\s*→\s*warm\s+`([\d.]+)\s*ms`\s*\(\*\*([\d.]+)x faster\*\*\)/i);
  const statCache = statMatch
    ? { coldMs: Number(statMatch[1]), warmMs: Number(statMatch[2]), speedup: Number(statMatch[3]) }
    : { coldMs: 12.61, warmMs: 3.76, speedup: 3.4 };

  return { rows, total, statCache };
}

function parseGlossary(md) {
  const terms = [];
  const languageSection = md.split(/^##\s+Language\s*$/m)[1] || md;
  const chunks = languageSection.split(/\n(?=\*\*)/);
  for (const chunk of chunks) {
    const m = chunk.match(/^\*\*`?([^`*]+)`?\*\*:\s*\n([\s\S]+)$/);
    if (!m) continue;
    const term = m[1].trim();
    const body = m[2].trim();
    const avoidMatch = body.match(/_Avoid_:\s*(.+)$/m);
    const definition = body.replace(/_Avoid_:\s*(.+)$/m, '').trim();
    const avoid = avoidMatch ? avoidMatch[1].trim() : '';
    terms.push({
      term,
      id: slugify(term),
      definition,
      avoid,
    });
  }
  return terms;
}

function readOptionalText(relPath) {
  const full = path.join(REPO_ROOT, relPath);
  return fs.existsSync(full) ? fs.readFileSync(full, 'utf8') : null;
}

function parseAbBenchmarks(md) {
  if (!md) return null;
  const num = (re, fallback) => {
    const m = md.match(re);
    return m ? Number(m[1].replace(/,/g, '')) : fallback;
  };
  return {
    files: num(/\((\d[\d,]*)\s+Files,\s+\d[\d,]*\s+Symbols/i, 2000),
    symbols: num(/Files,\s+(\d[\d,]*)\s+Symbols/i, 4080),
    coldIndexMs: num(/Cold Index \(CAS \+ AST \+ BM25\)\s*\|\s*([\d,]+\.\d+)\s*ms/i, 8379.38),
    incrementalReindexMs: num(/Incremental Re-index \(1 file\)\s*\|\s*([\d,]+\.\d+)\s*ms/i, 53.04),
    ltWorkspaceCreateMs: num(/Parallel Workspace Create \(3x, warm cache\)\s*\|\s*([\d,]+\.\d+)\s*ms/i, 155.44),
    gitWorkspaceCreateMs: num(/Parallel Workspace Create \(3x, warm cache\)\s*\|\s*[\d,]+\.\d+\s*ms\s*\|\s*([\d,]+\.\d+)\s*ms/i, 859.13),
    semanticMergeMs: num(/Semantic Merge \(3x AST merge\)\s*\|\s*([\d,]+\.\d+)\s*ms/i, 496.11),
    gitMergeMs: num(/Semantic Merge \(3x AST merge\)\s*\|\s*[\d,]+\.\d+\s*ms\s*\|\s*([\d,]+\.\d+)\s*ms/i, 70.19),
    promotionGateMs: num(/PromotionGate Verify \(3x sandbox\)\s*\|\s*([\d,]+\.\d+)\s*ms/i, 434.96),
    ltNetTokens: num(/\*\*Net Session Tokens\*\*\s*\|\s*\*\*([\d,]+)\s*tokens\*\*/i, 3404),
    gitNetTokens: num(/\*\*Net Session Tokens\*\*\s*\|\s*\*\*[\d,]+\s*tokens\*\*\s*\|\s*\*\*([\d,]+)\s*tokens\*\*/i, 5395),
    tokenSavingsPct: num(/\(-[\d,]+\s*\/\s*-([\d.]+)%\)/i, 36.9),
    kvPrefixStablePct: num(/KV Prefix-Cache Stability[^|]*\|\s*([\d.]+)%/i, 100.0),
    ltConflictPct: num(/Merge Conflicts \(3 merges\)\s*\|\s*\*\*\d+\s*\(([\d.]+)%\)\*\*/i, 0.0),
    gitConflictPct: num(/Merge Conflicts \(3 merges\)\s*\|\s*\*\*\d+\s*\([\d.]+%\)\*\*\s*\|\s*\d+\s*\(([\d.]+)%\)/i, 33.3),
    ltPassRatePct: num(/Clean `PromotionGate` \/ Merge Pass Rate\s*\|\s*\*\*\d+\/\d+\s*\(([\d.]+)%\)\*\*/i, 100.0),
    gitPassRatePct: num(/Clean `PromotionGate` \/ Merge Pass Rate\s*\|\s*\*\*[\d/]+\s*\([\d.]+%\)\*\*\s*\|\s*([\d.]+)%/i, 66.7),
    scaleIncrementalMs: num(/Incremental Re-index \(1 file\):\s*`([\d.]+)\s*ms`/i, 44.37),
    scaleCowCloneMs: num(/Warm-Cache CoW Clone \(`local-apfs-cow`\):\s*`([\d.]+)\s*ms`/i, 196.84),
  };
}

function parseDir(relDir, category, excludeFiles = []) {
  const absDir = path.join(REPO_ROOT, relDir);
  if (!fs.existsSync(absDir)) return [];
  return fs
    .readdirSync(absDir)
    .filter((f) => f.endsWith('.md') && !excludeFiles.includes(f))
    .sort()
    .map((file) => {
      const content = fs.readFileSync(path.join(absDir, file), 'utf8');
      const slug = slugify(file);
      return {
        slug,
        file,
        category,
        title: extractTitle(content, file.replace(/\.md$/, '')),
        readingMinutes: estimateReadingMinutes(content),
        headings: extractHeadings(content),
        content,
      };
    });
}

const readmeMd = readText('README.md');
const glossaryMd = readText('GLOSSARY.md');
const specMd = readText('docs/specs/0001-lattice-v1.md');
const benchMd = readText('docs/benchmarks/README.md');
const abBenchMd = readOptionalText('docs/benchmarks/ab-results.md');
const strategyMd = readOptionalText('docs/strategy/positioning-and-roadmap.md');
const releaseMd = readOptionalText('docs/releases/v0.3.0.md');

const adrs = parseDir('docs/adr', 'adr').map((a) => {
  const numMatch = a.file.match(/^(\d{4})/);
  return {
    ...a,
    number: numMatch ? numMatch[1] : '',
  };
});

const research = parseDir('docs/research', 'research', ['competitive-landscape.md']);
const benchmarks = parseBenchmarks(benchMd);
const abBenchmarks = parseAbBenchmarks(abBenchMd);
const glossaryTerms = parseGlossary(glossaryMd);

const toDoc = (slug, md, fallbackTitle, category) =>
  md
    ? {
        slug,
        category,
        title: extractTitle(md, fallbackTitle),
        readingMinutes: estimateReadingMinutes(md),
        headings: extractHeadings(md),
        content: md,
      }
    : null;

const docsPayload = {
  generatedAt: new Date().toISOString(),
  spec: {
    slug: 'lattice-v1',
    title: extractTitle(specMd, 'Lattice v1 Specification'),
    readingMinutes: estimateReadingMinutes(specMd),
    headings: extractHeadings(specMd),
    content: specMd,
  },
  benchmarksDoc: {
    slug: 'benchmarks',
    title: extractTitle(benchMd, 'Benchmarks & Telemetry'),
    readingMinutes: estimateReadingMinutes(benchMd),
    headings: extractHeadings(benchMd),
    content: benchMd,
  },
  abBenchmarksDoc: toDoc('ab-results', abBenchMd, 'Parallel-Agent A/B Benchmark Results', 'benchmarks'),
  abBenchmarks,
  strategyDoc: toDoc('positioning-and-roadmap', strategyMd, 'Positioning & Roadmap', 'strategy'),
  releaseDoc: toDoc('v0-3-0', releaseMd, 'Lattice v0.3.0 Release Notes', 'release'),
  benchmarks,
  glossaryTerms,
  glossaryDoc: {
    slug: 'glossary',
    title: 'Domain Glossary',
    readingMinutes: estimateReadingMinutes(glossaryMd),
    headings: extractHeadings(glossaryMd),
    content: glossaryMd,
  },
  adrs,
  research,
  readme: readmeMd,
};

fs.writeFileSync(path.join(OUT_DIR, 'content.json'), JSON.stringify(docsPayload, null, 2));
console.log(
  `Generated content.json: ${adrs.length} ADRs, ${research.length} research docs, ${glossaryTerms.length} glossary terms, ${benchmarks.rows.length} benchmark groups`
);
