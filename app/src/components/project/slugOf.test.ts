import fs from 'node:fs';
import path from 'node:path';
import { describe, expect, it } from 'vitest';
import { slugOf } from './ProjectHeader';

// The list the command line's slug is held to as well: the page and `wzdr init` write the same one.
const CASES = JSON.parse(
  fs.readFileSync(
    path.resolve(import.meta.dirname, '../../../../crates/wzdr-core/tests/fixtures/project-slugs.json'),
    'utf8',
  ),
) as [string, string][];

describe('slugOf', () => {
  it.each(CASES)('writes %s as %s', (name, slug) => {
    expect(slugOf(name)).toBe(slug);
  });
});
