/** A text of a figure in the two languages of the guide: `[English, French]`. */
export type Words = readonly [en: string, fr: string];

export interface Box {
  id: string;
  label: Words;
  note?: Words;
  /** The part the page is about. */
  focus?: boolean;
  /** Alone in its row, it takes the whole width: its arrows to the boxes below stand further apart. */
  wide?: boolean;
}

/**
 * `[from, to, label?, way?]`: who acts on what. `way.via` sends the arrow round a side, its label written along
 * it; `way.side` puts the label of a straight arrow left of it; `way.at` moves a label along its arrow (0 to 1).
 */
export type Link = readonly [
  from: string,
  to: string,
  label?: Words | null,
  way?: { via?: 'left' | 'right'; side?: 'left' | 'right'; at?: number },
];

/** How something is organised: boxes in rows, named arrows between them, zones round some of the rows. */
export interface SchemaFigure {
  kind: 'schema';
  title: Words;
  rows: ReadonlyArray<ReadonlyArray<Box>>;
  /** What the arrows with no name mean, written under the drawing. */
  legend?: Words;
  links: ReadonlyArray<Link>;
  /**
   * `[name, first row, last row, where its name is written]`: what is inside, as against what is not. The name
   * goes on the side no arrow comes from: on top unless said.
   */
  zones?: ReadonlyArray<readonly [Words, number, number, 'bottom'?]>;
}

/** Branches that leave the main one and come back to it, read from top to bottom: a schema of a repository. */
export interface BranchesFigure {
  kind: 'branches';
  title: Words;
  /** The names of the branches, the main one first. */
  lanes: Words[];
  /** One commit a step, on the branch of that place; `from` starts it there, `into` brings it back there. */
  steps: ReadonlyArray<{ on: number; label: Words; from?: number; into?: number }>;
}

/** States or steps: nodes stacked in the order given, arrows between them. */
export interface FlowFigure {
  kind: 'flow';
  title: Words;
  nodes: Record<string, Words>;
  /** `[from, to, label?]`. An arrow to the next node runs straight down; any other goes round on the right. */
  edges: ReadonlyArray<readonly [string, string, Words?]>;
}

/** Exchanges between two to four parties, in time order. */
export interface SequenceFigure {
  kind: 'sequence';
  title: Words;
  actors: Words[];
  /** `[from, to, label]`, the parties by their place in `actors`. */
  messages: ReadonlyArray<readonly [number, number, Words]>;
}

export type FigureDef = SchemaFigure | BranchesFigure | FlowFigure | SequenceFigure;
