import { render, screen } from '@testing-library/react';
import { expect, it } from 'vitest';
import { App } from './App';
import { t } from './i18n';
import en from './i18n/en.json';

it('t05_app_renders_the_catalogue_and_a_missing_key_returns_itself', () => {
  render(<App />);
  expect(screen.getByRole('heading').textContent).toBe(en['app.name']);
  expect(t('missing.key')).toBe('missing.key');
});
