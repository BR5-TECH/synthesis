/**
 * The edge diagram of the change request tab (`CRA-change-request-approval.md`
 * CRA-FR-VPAG, CRA-FR-WGYA): each task as a node, each `blocks` edge as an
 * arrow, each proposed edge with **Accept** on it, and each overlap with no
 * edge as a dashed line. Nodes stand in columns by the length of the longest
 * chain of edges before them, and in queue order inside a column.
 */
import type { Edge, Overlap, ProposedEdge } from "./tabModel";

const NODE_W = 52;
const NODE_H = 24;
/** The gap between two columns holds the Accept of a proposed edge, clear of the nodes. */
const COL_W = 128;
const ROW_H = 44;
const PAD = 4;

export interface DiagramNode {
  id: string;
  label: string;
}

interface Placed extends DiagramNode {
  x: number;
  y: number;
}

/** CRA-FR-VPAG: the column of each node is the longest chain of edges before it. */
export function layout(nodes: readonly DiagramNode[], edges: readonly Edge[]): Placed[] {
  const depth = new Map<string, number>(nodes.map((n) => [n.id, 0]));
  // Relax the depths at most once for each node, so a cycle cannot loop.
  for (let round = 0; round < nodes.length; round += 1) {
    let moved = false;
    for (const e of edges) {
      const next = (depth.get(e.from) ?? 0) + 1;
      if (depth.has(e.to) && next > (depth.get(e.to) ?? 0) && next < nodes.length) {
        depth.set(e.to, next);
        moved = true;
      }
    }
    if (!moved) break;
  }
  const rows = new Map<number, number>();
  return nodes.map((n) => {
    const col = depth.get(n.id) ?? 0;
    const row = rows.get(col) ?? 0;
    rows.set(col, row + 1);
    return { ...n, x: PAD + col * COL_W, y: PAD + row * ROW_H };
  });
}

export function EdgeDiagram({
  nodes,
  edges,
  proposed,
  overlaps,
  selectedId,
  busy,
  onSelect,
  onAccept,
}: {
  nodes: readonly DiagramNode[];
  edges: readonly Edge[];
  proposed: readonly ProposedEdge[];
  overlaps: readonly Overlap[];
  selectedId: string | null;
  busy: boolean;
  onSelect: (id: string) => void;
  onAccept: (edge: ProposedEdge) => void;
}) {
  const placed = layout(nodes, [...edges, ...proposed]);
  const at = new Map(placed.map((p) => [p.id, p]));
  const labelOf = (id: string) => at.get(id)?.label ?? id;
  const width = Math.max(...placed.map((p) => p.x + NODE_W), NODE_W) + PAD;
  const height = Math.max(...placed.map((p) => p.y + NODE_H), NODE_H) + PAD + 8;
  const line = (from: string, to: string) => {
    const a = at.get(from);
    const b = at.get(to);
    if (!a || !b) return null;
    return { x1: a.x + NODE_W, y1: a.y + NODE_H / 2, x2: b.x, y2: b.y + NODE_H / 2 };
  };
  return (
    <div className="fac-edges" data-testid="cra-edges">
      <div className="fac-edges__canvas" style={{ width, height }}>
        <svg className="fac-edges__lines" width={width} height={height} aria-hidden="true">
          <defs>
            <marker id="fac-edge-arrow" viewBox="0 0 8 8" refX="7" refY="4" markerWidth="6" markerHeight="6" orient="auto">
              <path d="M0,0 L8,4 L0,8 z" className="fac-edges__head" />
            </marker>
          </defs>
          {edges.map((e) => {
            const l = line(e.from, e.to);
            return l && <line key={`e:${e.from}:${e.to}`} {...l} className="fac-edges__edge" markerEnd="url(#fac-edge-arrow)" />;
          })}
          {proposed.map((e) => {
            const l = line(e.from, e.to);
            return l && <line key={`p:${e.from}:${e.to}`} {...l} className="fac-edges__proposed" markerEnd="url(#fac-edge-arrow)" />;
          })}
          {overlaps.map((o) => {
            const a = at.get(o.a);
            const b = at.get(o.b);
            if (!a || !b) return null;
            // Two nodes in one row: the dashed line runs under them, clear of the arrows.
            const sameRow = a.y === b.y;
            return (
              <line
                key={`o:${o.a}:${o.b}`}
                x1={a.x + NODE_W / 2}
                y1={a.y + NODE_H + (sameRow ? 4 : 0)}
                x2={b.x + NODE_W / 2}
                y2={sameRow ? b.y + NODE_H + 4 : b.y > a.y ? b.y : b.y + NODE_H}
                className="fac-edges__overlap"
              />
            );
          })}
        </svg>
        {placed.map((p) => (
          <button
            key={p.id}
            type="button"
            className="fac-edges__node"
            style={{ left: p.x, top: p.y, width: NODE_W, height: NODE_H }}
            aria-pressed={p.id === selectedId}
            onClick={() => onSelect(p.id)}
          >
            {p.label}
          </button>
        ))}
        {proposed.map((e) => {
          const l = line(e.from, e.to);
          if (!l) return null;
          return (
            <button
              key={`a:${e.from}:${e.to}`}
              type="button"
              className="btn btn--sm fac-edges__accept"
              style={{ left: (l.x1 + l.x2) / 2, top: (l.y1 + l.y2) / 2 }}
              aria-label={`Accept the edge ${labelOf(e.from)} to ${labelOf(e.to)}`}
              disabled={busy}
              onClick={() => onAccept(e)}
            >
              Accept
            </button>
          );
        })}
      </div>
      <p className="fac-edges__legend">
        Arrow: blocks. Dashed: no edge, but the same files.
        {proposed.length > 0 && " A proposed edge waits for Accept."}
      </p>
    </div>
  );
}
