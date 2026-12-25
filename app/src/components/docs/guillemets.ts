/** French quotes hold their words: no line breaks just inside « and ». */
export function glued(text: string): string {
  return text.replace(/«\s+/g, '«\u00a0').replace(/\s+»/g, '\u00a0»');
}

interface Node {
  type: string;
  value?: string;
  children?: Node[];
}

function walk(node: Node) {
  // Code is left as written: it is copied into a terminal.
  if (node.type === 'text' && node.value) node.value = glued(node.value);
  node.children?.forEach(walk);
}

/** The same, on the text of a Markdown page. */
export function remarkGuillemets() {
  return walk;
}
