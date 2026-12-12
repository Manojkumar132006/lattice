import { useEffect, useState } from 'react';
import { Check, Copy } from 'lucide-react';
import { useTheme } from 'next-themes';
import { toast } from 'sonner';
import { codeToHtml } from 'shiki';

interface CodeBlockProps {
  code: string;
  language?: string;
  label?: string;
}

const LANG_ALIASES: Record<string, string> = {
  sh: 'bash',
  shell: 'bash',
  zsh: 'bash',
  rs: 'rust',
  ts: 'typescript',
  tsx: 'tsx',
  js: 'javascript',
  json: 'json',
  yml: 'yaml',
  yaml: 'yaml',
  toml: 'toml',
  md: 'markdown',
  scm: 'scheme',
  text: 'text',
  plaintext: 'text',
};

export function CodeBlock({ code, language = 'bash', label }: CodeBlockProps) {
  const { resolvedTheme } = useTheme();
  const [html, setHtml] = useState<string>('');
  const [copied, setCopied] = useState(false);

  const normalizedLang = LANG_ALIASES[language.toLowerCase()] || language.toLowerCase() || 'text';
  const trimmed = code.replace(/\n$/, '');

  useEffect(() => {
    let active = true;
    const theme = resolvedTheme === 'light' ? 'github-light-default' : 'github-dark-default';
    codeToHtml(trimmed, { lang: normalizedLang, theme })
      .then((res) => {
        if (active) setHtml(res);
      })
      .catch(() => {
        if (active) setHtml('');
      });
    return () => {
      active = false;
    };
  }, [trimmed, normalizedLang, resolvedTheme]);

  const handleCopy = async () => {
    try {
      await navigator.clipboard.writeText(trimmed);
      setCopied(true);
      toast.success('Copied to clipboard');
      window.setTimeout(() => setCopied(false), 1600);
    } catch {
      toast.error('Could not copy snippet');
    }
  };

  return (
    <div className="code-card">
      <div className="code-header">
        <span className="code-lang">{label || normalizedLang}</span>
        <button type="button" className="code-copy-btn" onClick={handleCopy} aria-label="Copy code">
          {copied ? <Check size={12} /> : <Copy size={12} />}
          {copied ? 'Copied' : 'Copy'}
        </button>
      </div>
      <div className="code-body">
        {html ? (
          <div dangerouslySetInnerHTML={{ __html: html }} />
        ) : (
          <pre>
            <code>{trimmed}</code>
          </pre>
        )}
      </div>
    </div>
  );
}
