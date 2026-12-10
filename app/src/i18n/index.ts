import en from './en.json';

const catalogue: Record<string, string> = en;

/** The text of `key`, its `{name}` places filled from `vars`; an unknown key is returned as it is. */
export function t(key: string, vars?: Record<string, string | number>): string {
  if (!Object.hasOwn(catalogue, key)) return key;
  const text = catalogue[key];
  if (!vars) return text;
  return text.replace(/\{(\w+)\}/g, (place: string, name: string) =>
    Object.hasOwn(vars, name) ? String(vars[name]) : place,
  );
}
