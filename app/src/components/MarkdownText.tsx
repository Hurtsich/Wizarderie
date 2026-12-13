import Markdown from 'react-markdown';

/** A link opens outside the page, and only an `http` or `https` address is one (GC19). */
function isWebAddress(url: string): boolean {
  return /^https?:\/\//i.test(url);
}

/**
 * A text written in Markdown, drawn without raw HTML. A link opens outside the page and only `http(s)` is one:
 * any other address (`mailto:`, `file:`, a relative path) is drawn as plain text. An image is shown as the same
 * kind of link: nothing is fetched by the page, and `react-markdown` already drops a `javascript:` address.
 */
export function MarkdownText({ text }: { text: string }) {
  return (
    <div className="wz-markdown">
      <Markdown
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
        }}
      >
        {text}
      </Markdown>
    </div>
  );
}
