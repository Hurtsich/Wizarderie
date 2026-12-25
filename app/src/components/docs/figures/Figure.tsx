import type { Box, FigureDef, FlowFigure, SchemaFigure, SequenceFigure, Words } from './types';
import { wrap } from './layout';

/** Every drawing is this wide in its own units: about one unit a pixel on a phone, so its text stays readable. */
const WIDTH = 360;
const LINE = 15;

type Say = (words: Words) => string;

function Lines({ x, y, lines, anchor = 'middle', className }: {
  x: number;
  y: number;
  lines: string[];
  anchor?: 'start' | 'middle' | 'end';
  className?: string;
}) {
  return (
    <text x={x} y={y} textAnchor={anchor} className={className}>
      {lines.map((line, i) => (
        <tspan key={i} x={x} dy={i === 0 ? 0 : LINE}>
          {line}
        </tspan>
      ))}
    </text>
  );
}

function Arrow({ d, tip, dir }: { d: string; tip: readonly [number, number]; dir: 'down' | 'left' | 'right' }) {
  const [x, y] = tip;
  const head =
    dir === 'down'
      ? `M${x - 4},${y - 7}L${x},${y}L${x + 4},${y - 7}Z`
      : dir === 'left'
        ? `M${x + 7},${y - 4}L${x},${y}L${x + 7},${y + 4}Z`
        : `M${x - 7},${y - 4}L${x},${y}L${x - 7},${y + 4}Z`;
  return (
    <>
      <path d={d} className="wz-fig-line" />
      <path d={head} className="wz-fig-head" />
    </>
  );
}

function Flow({ figure, say, label }: { figure: FlowFigure; say: Say; label: string }) {
  const ids = Object.keys(figure.nodes);
  const straight = (from: string, to: string) => ids.indexOf(to) === ids.indexOf(from) + 1;
  const down = new Map(figure.edges.filter(([f, t]) => straight(f, t)).map(([f, , words]) => [f, words]));
  const side = figure.edges.filter(([f, t]) => !straight(f, t));
  const nodeRight = side.length > 0 ? 222 : 340;
  const nodeLeft = side.length > 0 ? 8 : 20;
  const centre = (nodeLeft + nodeRight) / 2;
  const chars = Math.floor((nodeRight - nodeLeft - 16) / 7.2);

  const placed: Record<string, { top: number; height: number; lines: string[] }> = {};
  let y = 4;
  ids.forEach((id, i) => {
    const lines = wrap(say(figure.nodes[id]), chars);
    const height = 18 + lines.length * LINE;
    placed[id] = { top: y, height, lines };
    y += height;
    if (i === ids.length - 1) return;
    const words = down.get(id);
    const count = words ? wrap(say(words), Math.floor((nodeRight - centre - 10) / 6.4)).length : 0;
    y += down.has(id) ? Math.max(30, count * LINE + 16) : 14;
  });
  const height = y + 4;

  // Each arrow round the side has its own lane (the shortest innermost) and its own point of arrival, and its
  // label stands where it leaves: two of them are never confused.
  const span = ([from, to]: (typeof side)[number]) => Math.abs(ids.indexOf(to) - ids.indexOf(from));
  const lanes = [...side].sort((l, r) => span(l) - span(r));
  const arrivals = (to: string) => side.filter((edge) => edge[1] === to);
  const around = side.map((edge) => {
    const [from, to, words] = edge;
    const into = arrivals(to);
    const leaves = placed[from].top + placed[from].height / 2 + 6;
    const arrives = placed[to].top + (placed[to].height * (into.indexOf(edge) + 1)) / (into.length + 1) - 6;
    const lane = nodeRight + 92 + lanes.indexOf(edge) * (side.length > 2 ? 10 : 16);
    return { leaves, arrives, lane, lines: words ? wrap(say(words), 13) : [] };
  });

  return (
    <svg viewBox={`0 0 ${WIDTH} ${height}`} role="img" aria-label={label}>
      {ids.map((id) => {
        const node = placed[id];
        return (
          <g key={id}>
            <rect x={nodeLeft} y={node.top} width={nodeRight - nodeLeft} height={node.height} rx={8} className="wz-fig-node" />
            <Lines x={centre} y={node.top + 21} lines={node.lines} />
          </g>
        );
      })}
      {ids.slice(0, -1).map((id, i) => {
        if (!down.has(id)) return null;
        const from = placed[id].top + placed[id].height;
        const to = placed[ids[i + 1]].top;
        const words = down.get(id);
        const lines = words ? wrap(say(words), Math.floor((nodeRight - centre - 10) / 6.4)) : [];
        return (
          <g key={id}>
            <Arrow d={`M${centre},${from}V${to - 5}`} tip={[centre, to]} dir="down" />
            <Lines
              x={centre + 8}
              y={(from + to) / 2 - ((lines.length - 1) * LINE) / 2 + 4}
              lines={lines}
              anchor="start"
              className="wz-fig-label"
            />
          </g>
        );
      })}
      {around.map(({ leaves, arrives, lane, lines }, i) => (
        <g key={i}>
          <Arrow d={`M${nodeRight},${leaves}H${lane}V${arrives}H${nodeRight + 6}`} tip={[nodeRight, arrives]} dir="left" />
          <Lines
            x={nodeRight + 8}
            y={leaves - 5 - (lines.length - 1) * LINE}
            lines={lines}
            anchor="start"
            className="wz-fig-label wz-fig-halo"
          />
        </g>
      ))}
    </svg>
  );
}

function Sequence({ figure, say, label }: { figure: SequenceFigure; say: Say; label: string }) {
  const column = WIDTH / figure.actors.length;
  const at = (i: number) => column * i + column / 2;
  const heads = figure.actors.map((actor) => wrap(say(actor), Math.floor((column - 10) / 7.2)));
  const head = 14 + Math.max(...heads.map((lines) => lines.length)) * LINE;
  let y = head + 8;
  const rows = figure.messages.map(([from, to, words]) => {
    const self = from === to;
    const span = self ? column : Math.max(column * Math.abs(to - from), 150);
    const lines = wrap(say(words), Math.floor(span / 6.6));
    const top = y + 14;
    const arrow = top + (lines.length - 1) * LINE + 9;
    y = arrow + (self ? 16 : 6);
    return { from, to, self, lines, top, arrow };
  });
  const height = y + 8;

  return (
    <svg viewBox={`0 0 ${WIDTH} ${height}`} role="img" aria-label={label}>
      {figure.actors.map((_, i) => (
        <g key={i}>
          <path d={`M${at(i)},${head}V${height - 2}`} className="wz-fig-life" />
          <rect x={column * i + 3} y={2} width={column - 6} height={head - 2} rx={8} className="wz-fig-node" />
          <Lines x={at(i)} y={19} lines={heads[i]} />
        </g>
      ))}
      {rows.map((row, i) => {
        const a = at(row.from);
        const b = at(row.to);
        const half = (Math.max(...row.lines.map((line) => line.length)) * 6.4) / 2 + 2;
        const middle = Math.min(Math.max((a + b) / 2, half), WIDTH - half);
        // A step of one party points away from the nearer edge.
        const turn = a + 30 > WIDTH - 10 ? -26 : 26;
        return (
          <g key={i}>
            <Lines x={middle} y={row.top} lines={row.lines} className="wz-fig-label wz-fig-halo" />
            {row.self ? (
              <Arrow
                d={`M${a},${row.arrow - 3}h${turn}v11H${a + Math.sign(turn) * 6}`}
                tip={[a, row.arrow + 8]}
                dir={turn > 0 ? 'left' : 'right'}
              />
            ) : (
              <Arrow d={`M${a},${row.arrow}H${b - Math.sign(b - a) * 5}`} tip={[b, row.arrow]} dir={b > a ? 'right' : 'left'} />
            )}
          </g>
        );
      })}
    </svg>
  );
}

function Boxes({ boxes, say }: { boxes: Box[]; say: Say }) {
  return (
    <ul className="wz-fig-boxes">
      {boxes.map((box, i) => (
        <li key={i} className={box.focus ? 'wz-fig-box wz-fig-focus' : 'wz-fig-box'}>
          <span className="wz-fig-name">{say(box.label)}</span>
          {box.note ? <span className="wz-fig-note">{say(box.note)}</span> : null}
          {box.items ? <Boxes boxes={box.items} say={say} /> : null}
        </li>
      ))}
    </ul>
  );
}

function Schema({ figure, say }: { figure: SchemaFigure; say: Say }) {
  return <Boxes boxes={figure.boxes} say={say} />;
}

/** The same content as words, for a reader who does not see the arrows. */
function Told({ figure, say }: { figure: FlowFigure | SequenceFigure; say: Say }) {
  const rows =
    figure.kind === 'flow'
      ? figure.edges.map(([from, to, words]) => [say(figure.nodes[from]), say(figure.nodes[to]), words] as const)
      : figure.messages.map(([from, to, words]) => [say(figure.actors[from]), say(figure.actors[to]), words] as const);
  return (
    <ol className="wz-fig-told">
      {rows.map(([from, to, words], i) => {
        const line = [`${from} → ${to}`, ...(words ? [say(words)] : [])].join(': ');
        return <li key={i}>{line}</li>;
      })}
    </ol>
  );
}

export function Figure({ figure, language }: { figure: FigureDef; language: 'en' | 'fr' }) {
  const say: Say = (words) => words[language === 'fr' ? 1 : 0];
  const title = say(figure.title);
  const kind = figure.kind === 'schema' ? 'Schema' : language === 'fr' ? 'Graphe' : 'Graph';
  const name = language === 'fr' && figure.kind === 'schema' ? 'Schéma' : kind;
  return (
    <figure className={`wz-fig wz-fig-${figure.kind}`}>
      <figcaption>
        <span className="wz-fig-kind">{name}</span> {title}
      </figcaption>
      {figure.kind === 'schema' ? <Schema figure={figure} say={say} /> : null}
      {figure.kind === 'flow' ? <Flow figure={figure} say={say} label={title} /> : null}
      {figure.kind === 'sequence' ? <Sequence figure={figure} say={say} label={title} /> : null}
      {figure.kind === 'schema' ? null : <Told figure={figure} say={say} />}
    </figure>
  );
}
