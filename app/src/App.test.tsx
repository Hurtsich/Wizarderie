import { cleanup, render, screen } from '@testing-library/react';
import { ESLint } from 'eslint';
import { afterEach, describe, expect, it } from 'vitest';
import { App } from './App';
import { t } from './i18n';
import en from './i18n/en.json';

afterEach(() => {
  cleanup();
});

describe('App and i18n rules', () => {
  it('t05_app_renders_the_catalogue_and_a_missing_key_returns_itself', () => {
    render(<App />);
    expect(screen.getByRole('heading').textContent).toBe(en['app.name']);
    expect(t('missing.key')).toBe('missing.key');
  });

  it('t05_no_component_holds_literal_user_facing_string', async () => {
    const eslint = new ESLint();

    const badText = await eslint.lintText(
      'export function Bad() { return <div>Literal text</div>; }',
      { filePath: 'src/components/Bad.tsx' },
    );
    expect(
      badText[0].messages.some((m) => m.ruleId === 'wzdr/no-literal-jsx-text'),
    ).toBe(true);

    const badAttr = await eslint.lintText(
      'export function BadAttr() { return <input placeholder="Literal" />; }',
      { filePath: 'src/components/BadAttr.tsx' },
    );
    expect(
      badAttr[0].messages.some((m) => m.ruleId === 'wzdr/no-literal-jsx-text'),
    ).toBe(true);

    const badExprs = await eslint.lintText(
      'export function B({x}:{x:boolean}) { return <div title={"Hello"}>{"Literal text"}{x ? "Yes" : `No way`}{x && "And"}</div>; }',
      { filePath: 'src/components/BadExprs.tsx' },
    );
    expect(
      badExprs[0].messages.filter((m) => m.ruleId === 'wzdr/no-literal-jsx-text').length,
    ).toBe(4);

    const results = await eslint.lintFiles(['src/**/*.tsx']);
    const violations = results.flatMap((r) =>
      r.messages
        .filter((m) => m.ruleId === 'wzdr/no-literal-jsx-text')
        .map((m) => `${r.filePath}:${m.line}:${m.message}`),
    );
    expect(violations).toEqual([]);
  });
});
