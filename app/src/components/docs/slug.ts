/**
 * Normalizes a Markdown heading into a URL-safe anchor id, ignoring case and accents.
 */
export function slug(heading: string): string {
  return heading
    .normalize('NFD')
    .replace(/[\u0300-\u036f]/g, '')
    .toLowerCase()
    // As the forge does: « a page's session » is `a-pages-session`.
    .replace(/['’]/g, '')
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-+|-+$/g, '');
}
