import ReactMarkdown from 'react-markdown';
import remarkGfm from 'remark-gfm';
import rehypeRaw from 'rehype-raw';
import rehypeSlug from 'rehype-slug';
import { CodeBlock } from './CodeBlock';

interface MarkdownViewProps {
  content: string;
  onNavigate?: (route: string) => void;
}

function resolveDocLink(href: string): string | null {
  if (!href) return null;
  if (href.startsWith('http://') || href.startsWith('https://') || href.startsWith('#')) {
    return null;
  }
  const clean = href.replace(/^\.\//, '').replace(/^\.\.\//, '').replace(/^\.\.\//, '');
  if (clean.includes('GLOSSARY.md')) return '/glossary';
  if (clean.includes('docs/specs/0001-lattice-v1.md')) return '/architecture';
  if (clean.includes('docs/benchmarks/README.md')) return '/benchmarks';
  const adrMatch = clean.match(/docs\/adr\/([^/#]+)\.md/);
  if (adrMatch) return `/adr/${adrMatch[1].toLowerCase().replace(/[^a-z0-9]+/g, '-')}`;
  const resMatch = clean.match(/docs\/research\/([^/#]+)\.md/);
  if (resMatch) return `/research/${resMatch[1].toLowerCase().replace(/[^a-z0-9]+/g, '-')}`;
  return null;
}

export function MarkdownView({ content, onNavigate }: MarkdownViewProps) {
  return (
    <div className="prose">
      <ReactMarkdown
        remarkPlugins={[remarkGfm]}
        rehypePlugins={[rehypeRaw, rehypeSlug]}
        components={{
          pre({ children }) {
            return <>{children}</>;
          },
          code({ className, children, ...props }) {
            const match = /language-([\w-]+)/.exec(className || '');
            const text = String(children).replace(/\n$/, '');
            const isBlock = Boolean(match) || text.includes('\n');
            if (isBlock) {
              return <CodeBlock code={text} language={match?.[1] || 'text'} />;
            }
            return (
              <code className={className} {...props}>
                {children}
              </code>
            );
          },
          a({ href = '', children, ...props }) {
            const internal = resolveDocLink(href);
            if (internal && onNavigate) {
              return (
                <a
                  href={`#${internal}`}
                  onClick={(e) => {
                    e.preventDefault();
                    onNavigate(internal);
                  }}
                  {...props}
                >
                  {children}
                </a>
              );
            }
            if (href.startsWith('http://') || href.startsWith('https://')) {
              return (
                <a href={href} target="_blank" rel="noreferrer" {...props}>
                  {children}
                </a>
              );
            }
            return (
              <a href={href} {...props}>
                {children}
              </a>
            );
          },
        }}
      >
        {content}
      </ReactMarkdown>
    </div>
  );
}
