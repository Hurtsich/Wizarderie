import { cleanup, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';
import { MarkdownText } from './MarkdownText';

afterEach(() => {
  cleanup();
});

describe('MarkdownText', () => {
  it('t09_a_script_and_a_javascript_link_render_neither', () => {
    const { container } = render(
      <MarkdownText
        text={'<script>window.hacked = 1</script>\n\n[bad](javascript:alert(1)) and ![pic](http://127.0.0.1:9/p.png) **ok**'}
      />,
    );
    expect(container.querySelector('script')).toBeNull();
    expect(container.querySelector('img')).toBeNull();
    expect(screen.getByText('bad').getAttribute('href') ?? '').toBe('');
    // An image is a link, opened outside the page.
    const pic = screen.getByText('pic') as HTMLAnchorElement;
    expect(pic.getAttribute('href')).toBe('http://127.0.0.1:9/p.png');
    expect(pic.getAttribute('target')).toBe('_blank');
    expect(screen.getByText('ok').tagName.toLowerCase()).toBe('strong');
  });

  it('t10_a_link_opens_outside_the_page_and_only_in_http_or_https', () => {
    render(
      <MarkdownText
        text={'[site](https://example.org/x) [mail](mailto:a@example.org) [file](file:///etc/passwd) [rel](/x)'}
      />,
    );
    const site = screen.getByText('site') as HTMLAnchorElement;
    expect(site.getAttribute('href')).toBe('https://example.org/x');
    expect(site.getAttribute('target')).toBe('_blank');
    expect(site.getAttribute('rel')).toBe('noreferrer noopener');
    for (const label of ['mail', 'file', 'rel']) {
      expect(screen.getByText(label).closest('a')).toBeNull();
    }
  });

  it('t11_renders_gfm_tables_strikethrough_and_task_lists', () => {
    const { container } = render(
      <MarkdownText
        text={[
          '| Col A | Col B |',
          '| --- | --- |',
          '| one | two |',
          '',
          '~~removed~~',
          '',
          '- [x] done',
          '- [ ] todo',
        ].join('\n')}
      />,
    );
    const table = container.querySelector('table');
    expect(table).not.toBeNull();
    expect(container.querySelectorAll('th').length).toBe(2);
    expect(container.querySelectorAll('td').length).toBe(2);
    expect(container.querySelector('del')?.textContent).toBe('removed');
    const boxes = container.querySelectorAll<HTMLInputElement>('input[type="checkbox"]');
    expect(boxes.length).toBe(2);
    expect(boxes[0].checked).toBe(true);
    expect(boxes[0].disabled).toBe(true);
    expect(boxes[1].checked).toBe(false);
    expect(boxes[1].disabled).toBe(true);
  });

  it('t12_table_cells_keep_script_and_javascript_as_text_and_bare_urls_only_http', () => {
    const { container } = render(
      <MarkdownText
        text={[
          '| Kind | Value |',
          '| --- | --- |',
          '| xss | <script>window.hacked=2</script> |',
          '| js | [click](javascript:alert(1)) |',
          '| mail | user@example.org |',
          '| web | https://example.org/doc |',
        ].join('\n')}
      />,
    );
    expect(container.querySelector('script')).toBeNull();
    expect(screen.getByText('click').closest('a')).toBeNull();
    expect(screen.getByText('user@example.org').closest('a')).toBeNull();
    const web = screen.getByText('https://example.org/doc') as HTMLAnchorElement;
    expect(web.tagName.toLowerCase()).toBe('a');
    expect(web.getAttribute('href')).toBe('https://example.org/doc');
    expect(web.getAttribute('target')).toBe('_blank');
    expect(web.getAttribute('rel')).toBe('noreferrer noopener');
  });

  it('leaves the characters as they are unless asked to show them', () => {
    const { container } = render(<MarkdownText text={'a\u202eb'} />);
    expect(container.textContent).toBe('a\u202eb');
  });
});
