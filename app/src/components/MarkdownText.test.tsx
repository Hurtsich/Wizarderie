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
});
