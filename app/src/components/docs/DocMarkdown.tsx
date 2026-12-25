import { isValidElement, useEffect, useState, type ReactNode } from 'react';
import Markdown from 'react-markdown';
import remarkGfm from 'remark-gfm';
import { t, useLocale } from '../../i18n';
import { resolveDocLink, type DocPage } from './pages';
import './figures/figures.css';
import { Figure } from './figures/Figure';
import { figureIn } from './figures';
import { slug } from './slug';
import { remarkGuillemets } from './guillemets';
import { sizeOfPicture } from './pictureSizes';

/** The guide's pictures, where docs/html keeps them: the pages there and this tab show the same files. */
const PICTURES = import.meta.glob('../../../../docs/html/images/*/*.webp', {
  query: '?url',
  import: 'default',
  eager: true,
}) as Record<string, string>;

/** The address of the picture a page of the guide writes as `../../html/images/<language>/<name>.webp`. */
function pictureOf(src: string): string | undefined {
  return PICTURES[`../../../../docs/html/images/${src.replace(/^\.\.\/\.\.\/html\/images\//, '')}`];
}

function isWebAddress(url: string): boolean {
  return /^https?:\/\//i.test(url);
}

function plainText(node: ReactNode): string {
  if (typeof node === 'string' || typeof node === 'number') return String(node);
  if (Array.isArray(node)) return node.map(plainText).join('');
  if (isValidElement<{ children?: ReactNode }>(node)) {
    return plainText(node.props.children);
  }
  return '';
}

function CodeBlock({ children }: { children?: ReactNode }) {
  const [copied, setCopied] = useState(false);

  useEffect(() => {
    if (!copied) return;
    const timer = window.setTimeout(() => setCopied(false), 1500);
    return () => window.clearTimeout(timer);
  }, [copied]);

  const handleCopy = () => {
    const text = plainText(children).replace(/\n$/, '');
    void navigator.clipboard?.writeText(text).then(() => setCopied(true));
  };

  return (
    <div className="group relative">
      <pre>{children}</pre>
      <button
        type="button"
        onClick={handleCopy}
        className="cursor-pointer px-2 py-0.5 text-xs font-medium"
        style={{
          position: 'absolute',
          top: 'var(--wz-space-xs)',
          right: 'var(--wz-space-xs)',
          backgroundColor: 'var(--wz-surface)',
          color: copied ? 'var(--wz-accent)' : 'var(--wz-text-muted)',
          border: '1px solid var(--wz-border)',
          borderRadius: 'var(--wz-radius-sm)',
        }}
      >
        {copied ? t('docs.copied') : t('docs.copy')}
      </button>
    </div>
  );
}

export function DocMarkdown({
  page,
  onNavigate,
}: {
  page: DocPage;
  onNavigate: (page: string, anchor?: string) => void;
}) {
  useLocale();
  const seen = new Map<string, number>();

  const nextHeadingId = (children: ReactNode): string => {
    const base = slug(plainText(children)) || 'section';
    const count = seen.get(base) ?? 0;
    seen.set(base, count + 1);
    return count === 0 ? base : `${base}-${count}`;
  };

  const renderHeading = (Tag: 'h1' | 'h2' | 'h3' | 'h4' | 'h5' | 'h6', children: ReactNode) => {
    const id = nextHeadingId(children);
    return (
      <Tag id={id}>
        {children}
        <a
          href={`#${id}`}
          className="wz-doc-anchor"
          aria-hidden="true"
          tabIndex={-1}
          onClick={(e) => {
            e.preventDefault();
            onNavigate(page.id, id);
          }}
        >
          {t('docs.anchorMark')}
        </a>
      </Tag>
    );
  };

  return (
    <div className="wz-markdown wz-doc-markdown">
      <Markdown
        remarkPlugins={[remarkGfm, remarkGuillemets]}
        components={{
          h1: ({ children }) => renderHeading('h1', children),
          h2: ({ children }) => renderHeading('h2', children),
          h3: ({ children }) => renderHeading('h3', children),
          h4: ({ children }) => renderHeading('h4', children),
          h5: ({ children }) => renderHeading('h5', children),
          h6: ({ children }) => renderHeading('h6', children),
          a: ({ href, children }) => {
            if (href && isWebAddress(href)) {
              return (
                <a href={href} rel="noreferrer noopener" target="_blank">
                  {children}
                </a>
              );
            }
            const target = href ? resolveDocLink(page, href, page.language) : null;
            if (target) {
              return (
                <button
                  type="button"
                  onClick={() => onNavigate(target.page, target.anchor)}
                  className="cursor-pointer text-left underline"
                  style={{ color: 'var(--wz-accent)' }}
                >
                  {children}
                </button>
              );
            }
            return <span>{children}</span>;
          },
          img: ({ src, alt }) => {
            const url = typeof src === 'string' ? pictureOf(src) : undefined;
            return url ? (
              <img
                src={url}
                alt={alt ?? ''}
                {...sizeOfPicture(String(src).replace(/^\.\.\/\.\.\/html\//, ''))}
                loading="lazy"
                className="wz-doc-picture"
              />
            ) : (
              <span>{alt || src || ''}</span>
            );
          },
          pre: ({ children }) => {
            const figure = figureIn(children);
            return figure ? <Figure figure={figure} language={page.language} /> : <CodeBlock>{children}</CodeBlock>;
          },
          input: ({ type, checked, ...rest }) =>
            type === 'checkbox' ? (
              <input {...rest} type="checkbox" checked={Boolean(checked)} disabled className="mr-1.5 align-middle" />
            ) : (
              <input {...rest} type={type} />
            ),
        }}
      >
        {page.text}
      </Markdown>
    </div>
  );
}
