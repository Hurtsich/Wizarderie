import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { DocMarkdown } from './DocMarkdown';
import type { DocPage } from './pages';
import { slug } from './slug';

afterEach(() => {
  cleanup();
});

function makePage(text: string, overrides: Partial<DocPage> = {}): DocPage {
  return {
    id: 'index',
    section: 'guide',
    title: 'Guide',
    text,
    language: 'en',
    ...overrides,
  };
}

describe('DocMarkdown', () => {
  it('t01_renders_gfm_tables_and_escapes_raw_html', () => {
    const md = [
      '| Name | Role |',
      '|---|---|',
      '| wzdr | board |',
      '',
      '<script>alert(1)</script> <b>bold</b>',
    ].join('\n');

    const { container } = render(<DocMarkdown page={makePage(md)} onNavigate={vi.fn()} />);
    expect(container.querySelector('table')).not.toBeNull();
    expect(screen.getByRole('columnheader', { name: 'Name' })).toBeTruthy();
    expect(screen.getByRole('cell', { name: 'board' })).toBeTruthy();
    expect(container.querySelector('script')).toBeNull();
    expect(container.querySelector('b')).toBeNull();
    expect(container.textContent).toContain('<script>alert(1)</script>');
  });

  it('t01_assigns_slug_ids_and_deduplicates_equal_headings', () => {
    const md = ['## Setup', '', '### Same title', '', '### Same title'].join('\n');
    const { container } = render(<DocMarkdown page={makePage(md)} onNavigate={vi.fn()} />);
    const h2 = container.querySelector('h2');
    const h3s = container.querySelectorAll('h3');

    expect(h2?.id).toBe(slug('Setup'));
    expect(h3s).toHaveLength(2);
    expect(h3s[0].id).toBe(slug('Same title'));
    expect(h3s[1].id).toBe(`${slug('Same title')}-1`);
    expect(h3s[0].id).not.toBe(h3s[1].id);
  });

  it('t01_routes_relative_doc_links_and_keeps_source_links_as_text', () => {
    const onNavigate = vi.fn();
    const md = [
      'See [CLI](./cli.md#commands) and [Hermes](harnesses/hermes.md#login).',
      'Also read [source](../crates/wzdr-core/src/rules.rs).',
      'Visit [example](https://example.com) and ![diagram](https://example.com/a.png).',
    ].join('\n\n');

    const { container } = render(
      <DocMarkdown
        page={makePage(md, { id: 'reference/workflow', section: 'reference' })}
        onNavigate={onNavigate}
      />,
    );

    const cliBtn = screen.getByRole('button', { name: 'CLI' });
    expect(cliBtn.getAttribute('href')).toBeNull();
    fireEvent.click(cliBtn);
    expect(onNavigate).toHaveBeenCalledWith('reference/cli', 'commands');

    const sourceEl = screen.getByText('source');
    expect(sourceEl.tagName).toBe('SPAN');
    expect(sourceEl.closest('a')).toBeNull();

    const extLink = screen.getByRole('link', { name: 'example' });
    expect(extLink.getAttribute('href')).toBe('https://example.com');
    expect(extLink.getAttribute('target')).toBe('_blank');
    expect(extLink.getAttribute('rel')).toContain('noopener');

    expect(container.querySelector('img')).toBeNull();
    expect(screen.getByText('diagram').tagName).toBe('SPAN');
  });

  it('shows a picture of the guide, and no other', () => {
    const md = '![board](../../html/images/en/board.webp)\n\n![gone](../../html/images/en/gone.webp)';
    const { container } = render(<DocMarkdown page={makePage(md)} onNavigate={vi.fn()} />);
    const pictures = container.querySelectorAll('img');
    expect(pictures).toHaveLength(1);
    expect(pictures[0].getAttribute('alt')).toBe('board');
    expect([pictures[0].getAttribute('width'), pictures[0].getAttribute('height')]).toEqual(['1100', '760']);
    expect(screen.getByText('gone').tagName).toBe('SPAN');
  });

  it('holds the words of French quotes, outside code', () => {
    const { container } = render(<DocMarkdown page={makePage('La colonne « En cours » : `« a »`.')} onNavigate={vi.fn()} />);
    expect(container.textContent).toContain('«\u00a0En cours\u00a0»');
    expect(container.querySelector('code')?.textContent).toBe('« a »');
  });

  it('keeps_inline_code_inside_the_rendered_page_heading', () => {
    const md = '# The Antigravity (`agy`) adapter';
    const { container } = render(
      <DocMarkdown
        page={makePage(md, {
          id: 'reference/harnesses/agy',
          section: 'reference',
          title: 'The Antigravity (agy) adapter',
        })}
        onNavigate={vi.fn()}
      />,
    );
    const h1 = container.querySelector('h1');
    expect(h1?.querySelector('code')?.textContent).toBe('agy');
  });
});
