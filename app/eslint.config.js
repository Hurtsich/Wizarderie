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
    function hasUserFacingString(expr) {
      if (!expr) return false;
      switch (expr.type) {
        case 'Literal':
          return typeof expr.value === 'string' && expr.value.trim().length > 0;
        case 'TemplateLiteral':
          return expr.quasis.some((q) => (q.value.cooked ?? q.value.raw ?? '').trim().length > 0);
        case 'ConditionalExpression':
          return hasUserFacingString(expr.consequent) || hasUserFacingString(expr.alternate);
        case 'LogicalExpression':
          return hasUserFacingString(expr.left) || hasUserFacingString(expr.right);
        case 'ParenthesizedExpression':
        case 'TSAsExpression':
        case 'TSTypeAssertion':
        case 'TSSatisfiesExpression':
          return hasUserFacingString(expr.expression);
        default:
          return false;
      }
    }

    return {
      JSXText(node) {
        const raw = node.value ?? '';
        if (raw.trim().length > 0) {
          context.report({ node, messageId: 'literalText' });
        }
      },
      JSXExpressionContainer(node) {
        if (node.parent?.type !== 'JSXElement' && node.parent?.type !== 'JSXFragment') {
          return;
        }
        if (hasUserFacingString(node.expression)) {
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
        } else if (
          node.value?.type === 'JSXExpressionContainer' &&
          hasUserFacingString(node.value.expression)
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
  { files: ['scripts/**/*.mjs'], languageOptions: { globals: { console: 'readonly', process: 'readonly' } } },
  {
    files: ['src/**/*.tsx'],
    // `docs-export` writes docs/html, outside the application: its words are in its own table, per language.
    ignores: ['src/**/*.test.tsx', 'src/docs-export/**'],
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
