import { isValidElement, type ReactNode } from 'react';
import { FIGURES } from './defs';
import type { FigureDef } from './types';

export { FIGURES };

/** The figure a fenced block names (```` ```figure ````, then its id), if `children` of a `pre` is one. */
export function figureIn(children: ReactNode): FigureDef | undefined {
  if (!isValidElement<{ className?: string; children?: ReactNode }>(children)) return undefined;
  if (children.props.className !== 'language-figure') return undefined;
  return FIGURES[String(children.props.children).trim()];
}
