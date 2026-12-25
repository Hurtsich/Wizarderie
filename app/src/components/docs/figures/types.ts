/** A text of a figure in the two languages of the guide: `[English, French]`. */
export type Words = readonly [en: string, fr: string];

export interface Box {
  label: Words;
  note?: Words;
  items?: Box[];
  /** The part the page is about. */
  focus?: boolean;
}

/** How something is organised: boxes inside boxes. */
export interface SchemaFigure {
  kind: 'schema';
  title: Words;
  boxes: Box[];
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

export type FigureDef = SchemaFigure | FlowFigure | SequenceFigure;
