import js from '@eslint/js';
import { defineConfig, globalIgnores } from 'eslint/config';
import tseslint from 'typescript-eslint';

const USER_FACING_ATTRS = new Set(['title', 'placeholder', 'aria-label', 'alt']);

/** @type {import('eslint').Rule.RuleModule} */
const noLiteralJsxText = {
  meta: {
    type: 'problem',
    docs: {
      description: 'Disallow literal user-facing strings in JSX; use t() from i18n instead.',
    },
    schema: [],
    messages: {
      literalText: 'User-facing text in JSX must go through t() rather than a literal string.',
      literalAttr:
        'User-facing attribute "{{name}}" in JSX must go through t() rather than a literal string.',
    },
  },
  create(context) {
    return {
      JSXText(node) {
        const raw = node.value ?? '';
        if (raw.trim().length > 0) {
          context.report({ node, messageId: 'literalText' });
        }
      },
      JSXAttribute(node) {
        const attrName = node.name?.name;
        if (!attrName || !USER_FACING_ATTRS.has(attrName)) return;
        if (
          node.value?.type === 'Literal' &&
          typeof node.value.value === 'string' &&
          node.value.value.trim().length > 0
        ) {
          context.report({
            node,
            messageId: 'literalAttr',
            data: { name: attrName },
          });
        }
      },
    };
  },
};

export default defineConfig(
  globalIgnores(['dist', 'src-tauri', 'src/api/schema.d.ts', 'test-results', 'playwright-report']),
  js.configs.recommended,
  tseslint.configs.recommended,
  {
    files: ['src/**/*.tsx'],
    ignores: ['src/**/*.test.tsx'],
    plugins: {
      wzdr: {
        rules: {
          'no-literal-jsx-text': noLiteralJsxText,
        },
      },
    },
    rules: {
      'wzdr/no-literal-jsx-text': 'error',
    },
  },
);
