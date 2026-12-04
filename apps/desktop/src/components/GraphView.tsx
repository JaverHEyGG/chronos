import { useEffect, useMemo, useRef, useState } from "react";
import type { BehaviorGraph, Event, EventKind } from "../api/types";
import { api } from "../api/client";

const NODE_W = 200;
const NODE_H = 44;
const COL_GAP = 56;
const ROW_GAP = 16;
const PAD = 24;

function kindColor(kind: EventKind): string {
  switch (kind) {
    case "input":
      return "#82aaff";
    case "action":
      return "#8b93a1";
    case "check":
      return "#d0a14a";
    case "decision":
      return "#c792ea";
    case "state_change":
      return "#6aab73";
    case "patch_applied":
      return "#56b6c2";
    case "checkpoint":
      return "#6d727c";
    case "log":
      return "#6d727c";
  }
}

interface GraphViewProps {
  recordingId: string;
  interaction?: number;
  selectedSeq: number | null;
  onSelectSeq: (seq: number) => void;
  onChangeInteraction: (interaction?: number) => void;
  refreshToken: number;
}

export function GraphView({
  recordingId,
  interaction,
  selectedSeq,
  onSelectSeq,
  onChangeInteraction,
  refreshToken,
}: GraphViewProps) {
  const [roots, setRoots] = useState<Event[]>([]);
  const [graph, setGraph] = useState<BehaviorGraph | null>(null);
  const [zoom, setZoom] = useState(1);
  const [pan, setPan] = useState({ x: 0, y: 0 });
  const dragRef = useRef<{ startX: number; startY: number; origX: number; origY: number; moved: boolean } | null>(null);

  useEffect(() => {
    let cancelled = false;
    api
      .queryEvents(recordingId, { kinds: ["input"] })
      .then((page) => {
        if (!cancelled) setRoots(page.events);
      })
      .catch(console.error);
    return () => {
      cancelled = true;
    };
  }, [recordingId, refreshToken]);

  useEffect(() => {
    let cancelled = false;
    api
      .behaviorGraph(recordingId, interaction)
      .then((g) => {
        if (!cancelled) setGraph(g);
      })
      .catch(console.error);
    return () => {
      cancelled = true;
    };
  }, [recordingId, interaction, refreshToken]);

  const layout = useMemo(() => {
    if (!graph || graph.nodes.length === 0) {
      return { width: 400, height: 240, positions: new Map<number, { x: number; y: number }>() };
    }
    let maxDepth = 0;
    let maxLane = 0;
    const positions = new Map<number, { x: number; y: number }>();
    for (const n of graph.nodes) {
      maxDepth = Math.max(maxDepth, n.depth);
      maxLane = Math.max(maxLane, n.lane);
      positions.set(n.seq, {
        x: PAD + n.depth * (NODE_W + COL_GAP),
        y: PAD + n.lane * (NODE_H + ROW_GAP),
      });
    }
    return {
      width: Math.max(480, PAD * 2 + (maxDepth + 1) * NODE_W + maxDepth * COL_GAP),
      height: Math.max(260, PAD * 2 + (maxLane + 1) * NODE_H + maxLane * ROW_GAP),
      positions,
    };
  }, [graph]);

  return (
    <div className="view-body">
      <div className="toolbar">
        <span style={{ color: "var(--muted)" }}>Interaction:</span>
        <select
          value={interaction ?? graph?.interaction ?? ""}
          onChange={(e) => {
            const v = e.target.value;
            onChangeInteraction(v ? Number(v) : undefined);
          }}
        >
          {roots.length === 0 && <option value="">All events</option>}
          {roots.map((r) => (
            <option key={r.seq} value={r.seq}>
              #{r.seq} — {String(r.params?.command ?? r.name)}
            </option>
          ))}
        </select>
        <div className="segmented" style={{ marginLeft: 8 }}>
          <button onClick={() => setZoom((z) => Math.max(0.5, Number((z - 0.15).toFixed(2))))}>
            −
          </button>
          <button
            onClick={() => {
              setZoom(1);
              setPan({ x: 0, y: 0 });
            }}
          >
            {Math.round(zoom * 100)}%
          </button>
          <button onClick={() => setZoom((z) => Math.min(2.0, Number((z + 0.15).toFixed(2))))}>
            +
          </button>
        </div>
        <span style={{ marginLeft: "auto", color: "var(--muted)", fontSize: 11.5 }}>
          Drag to pan · Wheel to zoom · Solid: causal · Dashed: sibling sequence
        </span>
      </div>

      {!graph || graph.nodes.length === 0 ? (
        <div className="empty-state">
          No behavior graph nodes for this recording yet.
        </div>
      ) : (
        <div
          style={{ flex: 1, overflow: "hidden", background: "var(--bg)", cursor: "grab" }}
          onWheel={(e) => {
            e.preventDefault();
            const delta = e.deltaY < 0 ? 0.1 : -0.1;
            setZoom((z) => Math.min(2.0, Math.max(0.5, Number((z + delta).toFixed(2)))));
          }}
          onMouseDown={(e) => {
            if (e.button !== 0) return;
            dragRef.current = {
              startX: e.clientX,
              startY: e.clientY,
              origX: pan.x,
              origY: pan.y,
              moved: false,
            };
          }}
          onMouseMove={(e) => {
            if (!dragRef.current) return;
            const dx = e.clientX - dragRef.current.startX;
            const dy = e.clientY - dragRef.current.startY;
            if (Math.abs(dx) > 3 || Math.abs(dy) > 3) {
              dragRef.current.moved = true;
            }
            setPan({
              x: dragRef.current.origX + dx,
              y: dragRef.current.origY + dy,
            });
          }}
          onMouseUp={() => {
            dragRef.current = null;
          }}
          onMouseLeave={() => {
            dragRef.current = null;
          }}
        >
          <svg
            width="100%"
            height="100%"
            viewBox={`0 0 ${layout.width} ${layout.height}`}
            preserveAspectRatio="xMinYMin meet"
          >
            <defs>
              <marker
                id="arrow-causal"
                viewBox="0 0 10 10"
                refX="9"
                refY="5"
                markerWidth="6"
                markerHeight="6"
                orient="auto-start-reverse"
              >
                <path d="M 0 1 L 10 5 L 0 9 z" fill="#6f7785" />
              </marker>
            </defs>

            <g transform={`translate(${pan.x}, ${pan.y}) scale(${zoom})`}>
              {graph.edges.map((edge, idx) => {
                const a = layout.positions.get(edge.from);
                const b = layout.positions.get(edge.to);
                if (!a || !b) return null;
                if (edge.kind === "causal") {
                  const x1 = a.x + NODE_W;
                  const y1 = a.y + NODE_H / 2;
                  const x2 = b.x;
                  const y2 = b.y + NODE_H / 2;
                  const mx = (x1 + x2) / 2;
                  return (
                    <path
                      key={`e-${idx}`}
                      d={`M ${x1} ${y1} C ${mx} ${y1}, ${mx} ${y2}, ${x2} ${y2}`}
                      fill="none"
                      stroke="#6f7785"
                      strokeWidth={1.3}
                      markerEnd="url(#arrow-causal)"
                    />
                  );
                }
                const x1 = a.x + NODE_W / 2;
                const y1 = a.y + NODE_H;
                const x2 = b.x + NODE_W / 2;
                const y2 = b.y;
                return (
                  <line
                    key={`e-${idx}`}
                    x1={x1}
                    y1={y1}
                    x2={x2}
                    y2={y2}
                    stroke="#494d57"
                    strokeWidth={1}
                    strokeDasharray="3 3"
                  />
                );
              })}

              {graph.nodes.map((node) => {
                const pos = layout.positions.get(node.seq);
                if (!pos) return null;
                const selected = node.seq === selectedSeq;
                const color = kindColor(node.kind);
                const title =
                  node.label.length > 26
                    ? `${node.label.slice(0, 23)}...`
                    : node.label;
                return (
                  <g
                    key={node.seq}
                    transform={`translate(${pos.x}, ${pos.y})`}
                    style={{ cursor: "pointer" }}
                    onClick={(e) => {
                      e.stopPropagation();
                      if (!dragRef.current?.moved) {
                        onSelectSeq(node.seq);
                      }
                    }}
                  >
                    <rect
                      width={NODE_W}
                      height={NODE_H}
                      rx={2}
                      fill={selected ? "#2f4a6b" : "#26282b"}
                      stroke={selected ? "#4f8fd6" : "#393b40"}
                      strokeWidth={selected ? 1.5 : 1}
                    />
                    <rect width={3} height={NODE_H} rx={1} fill={color} />
                    <text
                      x={10}
                      y={16}
                      fill="#8b8f96"
                      fontSize={10.5}
                      fontFamily="Cascadia Mono, Consolas, monospace"
                    >
                      #{node.seq} · {node.kind}
                    </text>
                    <text
                      x={10}
                      y={33}
                      fill="#d4d6da"
                      fontSize={11.5}
                      fontFamily="Cascadia Mono, Consolas, monospace"
                    >
                      {title}
                    </text>
                  </g>
                );
              })}
            </g>
          </svg>
        </div>
      )}
    </div>
  );
}
