import Markdown from 'react-markdown';
import remarkGfm from 'remark-gfm';
import { visible } from '../lib/visible';

/** A link opens outside the page, and only an `http` or `https` address is one (GC19). */
function isWebAddress(url: string): boolean {
  return /^https?:\/\//i.test(url);
}

/** A node of the tree the Markdown was read into, as far as `marked` looks at it. */
type Node = { type: string; value?: string; properties?: { alt?: unknown }; children?: Node[] };

/** `visible` on every line: the breaks of a paragraph or of a block of code are not hidden characters. */
function lines(text: string): string {
  return text.split(/\r?\n/).map(visible).join('\n');
}

/**
 * Writes the hidden characters by their code in all that is drawn. On the tree, not on the source: a reference
 * such as `&#x202e;` is a character only once read, and the source keeps its syntax. `raw` is the HTML that
 * `react-markdown` draws as text, `alt` the label of an image.
 */
function mark(node: Node) {
  if (node.type === 'text' || node.type === 'raw') node.value = lines(node.value ?? '');
  if (typeof node.properties?.alt === 'string') node.properties.alt = lines(node.properties.alt);
  node.children?.forEach(mark);
}

const marked = () => mark;

/**
 * A text written in Markdown (GFM: tables, strikethrough, task lists, autolinks), drawn without raw HTML.
 * A link opens outside the page and only `http(s)` is one: any other address (`mailto:`, `file:`, a relative
 * path) is drawn as plain text. An image is shown as the same kind of link: nothing is fetched by the page,
 * and `react-markdown` already drops a `javascript:` address. With `showHidden`, a character that draws nothing
 * or turns the text around is written by its code.
 */
export function MarkdownText({ text, showHidden = false }: { text: string; showHidden?: boolean }) {
  return (
    <div className="wz-markdown">
      <Markdown
        remarkPlugins={[remarkGfm]}
        rehypePlugins={showHidden ? [marked] : []}
        components={{
          a: ({ href, children }) =>
            href && isWebAddress(href) ? (
              <a href={href} rel="noreferrer noopener" target="_blank">
                {children}
              </a>
            ) : (
              <span>{children}</span>
            ),
          img: ({ src, alt }) => {
            const label = alt || src || '';
            if (!src || !isWebAddress(src)) return <span>{label}</span>;
            return (
              <a href={src} rel="noreferrer noopener" target="_blank">
                {label}
              </a>
            );
          },
          input: ({ type, checked, ...rest }) =>
            type === 'checkbox' ? (
              <input {...rest} type="checkbox" checked={Boolean(checked)} disabled className="mr-1.5 align-middle" />
            ) : (
              <input {...rest} type={type} />
            ),
        }}
      >
        {text}
      </Markdown>
    </div>
  );
}
