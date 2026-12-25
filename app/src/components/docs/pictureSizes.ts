import sizes from './pictures.json';

/** The size of a picture of the guide, named from docs/html (`images/en/board.webp`), as `make docs` read it. */
export function sizeOfPicture(name: string): { width?: number; height?: number } {
  const [width, height] = (sizes as Record<string, number[]>)[name] ?? [];
  return { width, height };
}
