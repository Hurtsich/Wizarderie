import type { BranchesFigure, FigureDef, FlowFigure, SchemaFigure, SequenceFigure, Words } from './types';
import { wrap } from './layout';
import { glued } from '../guillemets';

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
            y={leaves - 9 - (lines.length - 1) * LINE}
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

interface Rect {
  row: number;
  left: number;
  top: number;
  width: number;
  height: number;
  name: string[];
  note: string[];
}

/** An arrow along `points`, its head turned the way the last stretch goes. */
function Route({ points }: { points: ReadonlyArray<readonly [number, number]> }) {
  const [x, y] = points[points.length - 1];
  const [px, py] = points[points.length - 2];
  const length = Math.hypot(x - px, y - py) || 1;
  const [ux, uy] = [(x - px) / length, (y - py) / length];
  const back = (side: number) => `${x - ux * 7 - uy * side},${y - uy * 7 + ux * side}`;
  const way = [...points.slice(0, -1), [x - ux * 5, y - uy * 5] as const];
  return (
    <>
      <path d={`M${way.map((point) => point.join(',')).join('L')}`} className="wz-fig-line" />
      <path d={`M${back(4)}L${x},${y}L${back(-4)}Z`} className="wz-fig-head" />
    </>
  );
}

function Schema({ figure, say, label }: { figure: SchemaFigure; say: Say; label: string }) {
  const zoned = (row: number) => (figure.zones ?? []).find(([, first, last]) => row >= first && row <= last);
  const lanes = (side: 'left' | 'right') => figure.links.filter((link) => link[3]?.via === side);
  const edge = { left: 8 + lanes('left').length * 22, right: WIDTH - 8 - lanes('right').length * 22 };
  const rowOf = new Map(figure.rows.flatMap((row, i) => row.map((box) => [box.id, i] as const)));
  // A link between two boxes of one row is written between them: that row leaves it the room.
  const beside = (row: number) => figure.links.some(([f, t, , way]) => !way?.via && rowOf.get(f) === row && rowOf.get(t) === row);

  const rects: Record<string, Rect> = {};
  const zones: Array<{ name: string; top: number; height: number; label: number }> = [];
  let y = 4;
  figure.rows.forEach((row, i) => {
    const zone = zoned(i);
    if (i > 0) {
      const down = figure.links.filter(
        ([f, t, , way]) => !way?.via && Math.min(rowOf.get(f) ?? 0, rowOf.get(t) ?? 0) === i - 1 && rowOf.get(f) !== rowOf.get(t),
      );
      const lines = Math.max(1, ...down.map(([, , words]) => (words ? wrap(say(words), 18).length : 0)));
      y += Math.max(down.length > 3 ? 56 : 36, lines * LINE + 22);
      if (zoned(i - 1) && zoned(i - 1) !== zone) y += 6;
    }
    if (zone && zone[1] === i) y += zone[3] ? 8 : 22;
    const inset = zone ? 8 : 0;
    const gap = beside(i) ? 92 : 12;
    const span = edge.right - edge.left - inset * 2;
    // A box alone in its row does not take the whole width: what it is linked to stays readable beside it.
    const width = row.length === 1 ? (row[0].wide ? span : Math.min(span, 220)) : (span - gap * (row.length - 1)) / row.length;
    const left = edge.left + inset + (span - width * row.length - gap * (row.length - 1)) / 2;
    const chars = Math.floor((width - 12) / 7.4);
    const boxes = row.map((box) => ({ name: wrap(say(box.label), chars), note: box.note ? wrap(say(box.note), Math.floor((width - 12) / 6.3)) : [] }));
    const height = Math.max(...boxes.map((box) => 14 + (box.name.length + box.note.length) * LINE));
    row.forEach((box, j) => {
      rects[box.id] = { row: i, left: left + j * (width + gap), top: y, width, height, ...boxes[j] };
    });
    y += height;
    if (zone && zone[2] === i) {
      const first = Math.min(...figure.rows[zone[1]].map((box) => rects[box.id].top));
      const above = zone[3] ? 8 : 22;
      y += zone[3] ? 22 : 8;
      zones.push({ name: say(zone[0]), top: first - above, height: y - first + above, label: zone[3] ? y - 7 : first - above + 15 });
    }
  });
  const height = y + 4;

  const routes = figure.links.map(([from, to, words, way]) => {
    const a = rects[from];
    const b = rects[to];
    const lines = words ? wrap(say(words), way?.via ? 40 : beside(a.row) && a.row === b.row ? 12 : 18) : [];
    const at = way?.at ?? 0.5;
    if (way?.via) {
      const lane = lanes(way.via).findIndex((l) => l[0] === from && l[1] === to);
      const x = way.via === 'left' ? edge.left - 10 - lane * 22 : edge.right + 10 + lane * 22;
      const near = (rect: Rect) => (way.via === 'left' ? rect.left : rect.left + rect.width);
      const [ya, yb] = [a.top + a.height / 2, b.top + b.height / 2];
      const points = [[near(a), ya], [x, ya], [x, yb], [near(b), yb]] as const;
      return { points, lines, x, y: ya + (yb - ya) * at, anchor: 'middle' as const, turned: way.via === 'left' ? -90 : 90 };
    }
    if (a.row === b.row) {
      const right = b.left > a.left;
      const mid = a.top + a.height / 2;
      const back = figure.links.some((l) => l[0] === to && l[1] === from);
      const line = back ? mid + (right ? -9 : 9) : mid;
      const points = [[right ? a.left + a.width : a.left, line], [right ? b.left : b.left + b.width, line]] as const;
      const above = !back || right;
      const x = (points[0][0] + points[1][0]) / 2;
      return { points, lines, x, y: above ? line - 7 - (lines.length - 1) * LINE : line + 15, anchor: 'middle' as const, turned: 0 };
    }
    const down = b.row > a.row;
    const [upper, lower] = down ? [a, b] : [b, a];
    const from_ = Math.max(upper.left, lower.left);
    const till = Math.min(upper.left + upper.width, lower.left + lower.width);
    const pair = figure.links.filter((l) => (l[0] === from && l[1] === to) || (l[0] === to && l[1] === from));
    // Two arrows between the same boxes run side by side, each with its name on its own side.
    const twin = pair.length > 1 ? (down ? -1 : 1) : 0;
    let xu: number;
    let xl: number;
    if (till - from_ >= 40) {
      xu = xl = (from_ + till) / 2 + twin * Math.min(32, (till - from_) / 4);
    } else {
      xu = upper.left + upper.width / 2 + twin * 14;
      xl = lower.left + lower.width / 2 + twin * 14;
    }
    const top: [number, number] = [xu, upper.top + upper.height];
    const end: [number, number] = [xl, lower.top];
    const points = down ? [top, end] : [end, top];
    const t = way?.at ?? 0.5;
    const x = xu + (xl - xu) * t;
    const middle = top[1] + (end[1] - top[1]) * t - ((lines.length - 1) * LINE) / 2 + 4;
    // A name points away from the middle when the drawing has the room, so that two of one gap part ways.
    const long = Math.max(0, ...lines.map((line) => line.length)) * 6.3 + 9;
    const outward = x < WIDTH / 2 ? 'left' : 'right';
    const fits = outward === 'left' ? x - long >= 2 : x + long <= WIDTH - 2;
    const lean = fits && Math.abs(x - WIDTH / 2) > 12 ? outward : x + long <= WIDTH - 2 ? 'right' : 'left';
    const side = way?.side ?? (twin < 0 ? 'left' : twin > 0 ? 'right' : lean);
    return { points, lines, x: side === 'left' ? x - 7 : x + 7, y: middle, anchor: side === 'left' ? ('end' as const) : ('start' as const), turned: 0 };
  });

  return (
    <svg viewBox={`0 0 ${WIDTH} ${height}`} role="img" aria-label={label}>
      {zones.map((zone) => (
        <g key={zone.name}>
          <rect x={edge.left} y={zone.top} width={edge.right - edge.left} height={zone.height} rx={10} className="wz-fig-zone" />
          <Lines x={edge.left + 9} y={zone.label} lines={[zone.name]} anchor="start" className="wz-fig-label wz-fig-zone-name" />
        </g>
      ))}
      {routes.map((route, i) => (
        <Route key={i} points={route.points} />
      ))}
      {Object.entries(rects).map(([id, rect]) => {
        const x = rect.left + rect.width / 2;
        const focus = figure.rows[rect.row].find((box) => box.id === id)?.focus;
        const top = rect.top + (rect.height - (rect.name.length + rect.note.length) * LINE) / 2 + 11;
        return (
          <g key={id}>
            <rect x={rect.left} y={rect.top} width={rect.width} height={rect.height} rx={8} className={focus ? 'wz-fig-node wz-fig-focus' : 'wz-fig-node'} />
            <Lines x={x} y={top} lines={rect.name} className="wz-fig-name" />
            {rect.note.length > 0 ? <Lines x={x} y={top + rect.name.length * LINE} lines={rect.note} className="wz-fig-label" /> : null}
          </g>
        );
      })}
      {routes.map((route, i) =>
        route.lines.length === 0 ? null : route.turned ? (
          <text key={i} transform={`translate(${route.x} ${route.y}) rotate(${route.turned})`} textAnchor="middle" dy={-6} className="wz-fig-label">
            {route.lines.join(' ')}
          </text>
        ) : (
          <Lines key={i} x={route.x} y={route.y} lines={route.lines} anchor={route.anchor} className="wz-fig-label wz-fig-halo" />
        ),
      )}
    </svg>
  );
}

function Branches({ figure, say, label }: { figure: BranchesFigure; say: Say; label: string }) {
  const at = (lane: number) => 14 + lane * 30;
  const left = at(figure.lanes.length - 1) + 22;
  let y = 6;
  const rows = figure.steps.map((step) => {
    const lines = wrap(`${say(figure.lanes[step.on])} · ${say(step.label)}`, Math.floor((WIDTH - left) / 6.6));
    const row = { ...step, lines, y: y + 12 };
    y += Math.max(34, lines.length * LINE + 14);
    return row;
  });
  const height = y + 2;
  /** The first and the last row a branch stands on: its line runs between them. */
  const reach = (lane: number) => {
    const own = rows.filter((row) => row.on === lane);
    return lane === 0 ? [rows[0].y, rows[rows.length - 1].y] : [own[0]?.y ?? 0, own[own.length - 1]?.y ?? 0];
  };
  const curve = (x1: number, y1: number, x2: number, y2: number) => `M${x1},${y1}C${x1},${(y1 + y2) / 2} ${x2},${(y1 + y2) / 2} ${x2},${y2}`;

  return (
    <svg viewBox={`0 0 ${WIDTH} ${height}`} role="img" aria-label={label}>
      {figure.lanes.map((_, lane) => {
        const [first, last] = reach(lane);
        return <path key={lane} d={`M${at(lane)},${first}V${last}`} className={lane === 0 ? 'wz-fig-main' : 'wz-fig-line'} />;
      })}
      {rows.map((row, i) => {
        const before = rows.slice(0, i).reverse();
        const start = row.from === undefined ? undefined : before.find((other) => other.on === row.from);
        // Brought back: the curve leaves the last commit the branch made.
        const ended = row.into === undefined ? undefined : before.find((other) => other.on === row.into);
        return (
          <g key={i}>
            {start ? <path d={curve(at(start.on), start.y, at(row.on), row.y)} className="wz-fig-line" /> : null}
            {ended ? <Route points={[[at(ended.on), ended.y], [at(ended.on), row.y - 14], [at(row.on) + 6, row.y - 2]]} /> : null}
            <circle cx={at(row.on)} cy={row.y} r={5} className={row.on === 0 ? 'wz-fig-commit wz-fig-focus' : 'wz-fig-commit'} />
            <Lines x={left} y={row.y + 4} lines={row.lines} anchor="start" />
          </g>
        );
      })}
    </svg>
  );
}

/** The same content as words, for a reader who does not see the arrows. */
function told(figure: FigureDef, say: Say): string[] {
  const line = (from: string, to: string, words?: Words | null) => [`${from} → ${to}`, ...(words ? [say(words)] : [])].join(': ');
  switch (figure.kind) {
    case 'flow':
      return figure.edges.map(([from, to, words]) => line(say(figure.nodes[from]), say(figure.nodes[to]), words));
    case 'sequence':
      return figure.messages.map(([from, to, words]) => line(say(figure.actors[from]), say(figure.actors[to]), words));
    case 'branches':
      return figure.steps.map((step) => `${say(figure.lanes[step.on])}: ${say(step.label)}`);
    case 'schema': {
      const boxes = new Map(figure.rows.flat().map((box) => [box.id, say(box.label)]));
      const zones = (figure.zones ?? []).map(
        ([name, first, last]) => `${say(name)}: ${figure.rows.slice(first, last + 1).flat().map((box) => say(box.label)).join(', ')}`,
      );
      return [...zones, ...figure.links.map(([from, to, words]) => line(boxes.get(from) ?? from, boxes.get(to) ?? to, words))];
    }
  }
}

export function Figure({ figure, language }: { figure: FigureDef; language: 'en' | 'fr' }) {
  const say: Say = (words) => glued(words[language === 'fr' ? 1 : 0]);
  const title = say(figure.title);
  const schema = figure.kind === 'schema' || figure.kind === 'branches';
  const name = language === 'fr' ? (schema ? 'Schéma' : 'Graphe') : schema ? 'Schema' : 'Graph';
  return (
    <figure className={`wz-fig wz-fig-${figure.kind}`}>
      <figcaption>
        <span className="wz-fig-kind">{name}</span> {title}
      </figcaption>
      {figure.kind === 'schema' ? <Schema figure={figure} say={say} label={title} /> : null}
      {figure.kind === 'branches' ? <Branches figure={figure} say={say} label={title} /> : null}
      {figure.kind === 'flow' ? <Flow figure={figure} say={say} label={title} /> : null}
      {figure.kind === 'sequence' ? <Sequence figure={figure} say={say} label={title} /> : null}
      {figure.kind === 'schema' && figure.legend ? <p className="wz-fig-legend">{say(figure.legend)}</p> : null}
      <ol className="wz-fig-told">
        {told(figure, say).map((row, i) => (
          <li key={i}>{row}</li>
        ))}
      </ol>
    </figure>
  );
}
