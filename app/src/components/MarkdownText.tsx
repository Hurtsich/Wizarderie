import Markdown from 'react-markdown';

/**
 * A text written in Markdown, drawn without raw HTML. An image is shown as a link: nothing is fetched by the
 * page, and `react-markdown` already drops a `javascript:` address.
 */
export function MarkdownText({ text }: { text: string }) {
  return (
    <div className="wz-markdown">
      <Markdown
        components={{
          img: ({ src, alt }) => {
            const label = alt || src || '';
            if (!src) return <span>{label}</span>;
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
