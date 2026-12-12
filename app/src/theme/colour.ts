/**
 * Colour arithmetic of the theme: pure, no DOM. `mix` works in OKLab, `contrast` is WCAG 2's ratio, `palette`
 * reads the colours out of `tokens.css` so that the style sheet stays the one source of the palette (plan §12).
 */

type Rgb = [number, number, number];
type Lab = [number, number, number];

function parseHex(hex: string): Rgb {
  const body = hex.trim().replace(/^#/, '');
  const full = body.length === 3 ? [...body].map((c) => c + c).join('') : body;
  if (!/^[0-9a-fA-F]{6}$/.test(full)) throw new Error(`not a colour: ${hex}`);
  return [0, 2, 4].map((i) => parseInt(full.slice(i, i + 2), 16) / 255) as Rgb;
}

function toHex(rgb: Rgb): string {
  return `#${rgb
    .map((c) => Math.round(Math.min(1, Math.max(0, c)) * 255).toString(16).padStart(2, '0'))
    .join('')}`;
}

const toLinear = (c: number) => (c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4);
const fromLinear = (c: number) => (c <= 0.0031308 ? c * 12.92 : 1.055 * c ** (1 / 2.4) - 0.055);

function toLab(rgb: Rgb): Lab {
  const [r, g, b] = rgb.map(toLinear) as Rgb;
  const l = Math.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b);
  const m = Math.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b);
  const s = Math.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b);
  return [
    0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s,
    1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s,
    0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s,
  ];
}

function fromLab([L, a, b]: Lab): Rgb {
  const l = (L + 0.3963377774 * a + 0.2158037573 * b) ** 3;
  const m = (L - 0.1055613458 * a - 0.0638541728 * b) ** 3;
  const s = (L - 0.0894841775 * a - 1.291485548 * b) ** 3;
  return [
    4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
    -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
    -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s,
  ].map(fromLinear) as Rgb;
}

/** `share` of the way from `a` to `b`, mixed in OKLab; `#rrggbb`. Endpoints come back as they were. */
export function mix(a: string, b: string, share: number): string {
  if (share <= 0) return toHex(parseHex(a));
  if (share >= 1) return toHex(parseHex(b));
  const [la, lb] = [toLab(parseHex(a)), toLab(parseHex(b))];
  return toHex(fromLab(la.map((v, i) => v + (lb[i] - v) * share) as Lab));
}

function luminance(hex: string): number {
  const [r, g, b] = parseHex(hex).map(toLinear) as Rgb;
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

/** WCAG 2 contrast ratio of two colours, 1 to 21. */
export function contrast(a: string, b: string): number {
  const [x, y] = [luminance(a), luminance(b)].sort((p, q) => q - p);
  return (x + 0.05) / (y + 0.05);
}

const SELECTOR = { light: ':root', dark: ":root[data-theme='dark']" } as const;

/**
 * The `--wz-*` colours (written as hex) of one scheme's own block of `tokens.css`, by name without the
 * prefix. The dark block is read alone, not merged over the light one: a name missing from it is a gap.
 */
export function palette(css: string, scheme: 'light' | 'dark'): Record<string, string> {
  const selector = SELECTOR[scheme];
  const pattern = new RegExp(`(?:^|\\n)${selector.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}\\s*\\{([^}]*)\\}`);
  const block = pattern.exec(css)?.[1];
  if (block === undefined) throw new Error(`no block ${selector} in the style sheet`);
  const colours: Record<string, string> = {};
  for (const [, name, value] of block.matchAll(/--wz-([a-z0-9-]+)\s*:\s*(#[0-9a-fA-F]{3,6})\s*;/g)) {
    colours[name] = value.toLowerCase();
  }
  return colours;
}
