/** Breaks `text` into lines of at most `max` characters, at spaces; a longer word keeps its own line. */
export function wrap(text: string, max: number): string[] {
  const lines: string[] = [];
  // French punctuation stays with its word: no line opens on « : » or « » ».
  for (const word of text.replace(/ ([:?!»])/g, '\u00a0$1').replace(/« /g, '«\u00a0').split(' ')) {
    const last = lines[lines.length - 1];
    if (last !== undefined && `${last} ${word}`.length <= max) lines[lines.length - 1] = `${last} ${word}`;
    else lines.push(word);
  }
  return lines;
}
