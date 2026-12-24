/**
 * The characters a page draws as nothing, or that move the ones around them: controls, the marks that turn the
 * direction of a text (« Trojan Source »), the spaces of no width. The joiners of emoji and scripts stay as they are.
 */
// eslint-disable-next-line no-control-regex
const HIDDEN = /[\u0000-\u0008\u000a-\u001f\u007f-\u009f\u061c\u200b\u200e\u200f\u2028-\u202e\u2060-\u2069\ufeff]/g;

/** A name or a line of code written by an agent, with nothing of it hidden from who reads it. */
export function visible(text: string): string {
  return text.replace(HIDDEN, (char) => {
    if (char === '\r') return '␍';
    if (char === '\n') return '␊';
    return `⟨U+${char.charCodeAt(0).toString(16).toUpperCase().padStart(4, '0')}⟩`;
  });
}
