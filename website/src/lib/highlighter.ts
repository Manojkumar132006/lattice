import { createHighlighterCore } from 'shiki/core';
import { createJavaScriptRegexEngine } from 'shiki/engine/javascript';
import githubDarkDefault from '@shikijs/themes/github-dark-default';
import githubLightDefault from '@shikijs/themes/github-light-default';
import bash from '@shikijs/langs/bash';
import rust from '@shikijs/langs/rust';
import json from '@shikijs/langs/json';
import typescript from '@shikijs/langs/typescript';
import javascript from '@shikijs/langs/javascript';
import python from '@shikijs/langs/python';
import go from '@shikijs/langs/go';
import yaml from '@shikijs/langs/yaml';
import toml from '@shikijs/langs/toml';
import markdown from '@shikijs/langs/markdown';
import scheme from '@shikijs/langs/scheme';
import diff from '@shikijs/langs/diff';
import sql from '@shikijs/langs/sql';

type HighlighterInstance = Awaited<ReturnType<typeof createHighlighterCore>>;

let instancePromise: Promise<HighlighterInstance> | null = null;

const SUPPORTED_LANGS = new Set([
  'bash',
  'rust',
  'json',
  'typescript',
  'javascript',
  'python',
  'go',
  'yaml',
  'toml',
  'markdown',
  'scheme',
  'diff',
  'sql',
]);

const LANG_ALIASES: Record<string, string> = {
  sh: 'bash',
  shell: 'bash',
  zsh: 'bash',
  console: 'bash',
  rs: 'rust',
  ts: 'typescript',
  tsx: 'typescript',
  js: 'javascript',
  jsx: 'javascript',
  yml: 'yaml',
  md: 'markdown',
  scm: 'scheme',
  py: 'python',
  txt: 'text',
  plaintext: 'text',
};

function getHighlighter() {
  if (!instancePromise) {
    instancePromise = createHighlighterCore({
      themes: [githubDarkDefault, githubLightDefault],
      langs: [
        bash,
        rust,
        json,
        typescript,
        javascript,
        python,
        go,
        yaml,
        toml,
        markdown,
        scheme,
        diff,
        sql,
      ],
      engine: createJavaScriptRegexEngine(),
    });
  }
  return instancePromise;
}

export function normalizeLanguage(lang: string): string {
  const lower = (lang || 'text').toLowerCase().trim();
  const mapped = LANG_ALIASES[lower] || lower;
  return SUPPORTED_LANGS.has(mapped) ? mapped : 'text';
}

export async function highlightCode(
  code: string,
  lang: string,
  isLight: boolean
): Promise<string> {
  const resolved = normalizeLanguage(lang);
  if (resolved === 'text') return '';
  const hl = await getHighlighter();
  return hl.codeToHtml(code, {
    lang: resolved,
    theme: isLight ? 'github-light-default' : 'github-dark-default',
  });
}
