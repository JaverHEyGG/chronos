import { useEffect, useMemo, useState } from "react";
import type { Snapshot, StateChange } from "../api/types";
import { api } from "../api/client";
import { JsonTree } from "./JsonTree";

interface StateViewProps {
  recordingId: string;
  refreshToken: number;
}

export function StateView({ recordingId, refreshToken }: StateViewProps) {
  const [snapshots, setSnapshots] = useState<Snapshot[]>([]);
  const [selectedSeq, setSelectedSeq] = useState<number | null>(null);
  const [showDiff, setShowDiff] = useState(false);
  const [diffRows, setDiffRows] = useState<StateChange[]>([]);

  useEffect(() => {
    let cancelled = false;
    api
      .listSnapshots(recordingId)
      .then((list) => {
        if (!cancelled) {
          setSnapshots(list);
          if (list.length > 0 && !list.some((s) => s.seq === selectedSeq)) {
            setSelectedSeq(list[list.length - 1].seq);
          }
        }
      })
      .catch(console.error);
    return () => {
      cancelled = true;
    };
  }, [recordingId, refreshToken]);

  const selectedIdx = useMemo(
    () => snapshots.findIndex((s) => s.seq === selectedSeq),
    [snapshots, selectedSeq],
  );
  const selected = selectedIdx >= 0 ? snapshots[selectedIdx] : null;
  const previous = selectedIdx > 0 ? snapshots[selectedIdx - 1] : null;

  useEffect(() => {
    if (!showDiff || !selected || !previous) {
      setDiffRows([]);
      return;
    }
    let cancelled = false;
    api
      .diffSnapshots(recordingId, previous.seq, selected.seq)
      .then((rows) => {
        if (!cancelled) setDiffRows(rows);
      })
      .catch(console.error);
    return () => {
      cancelled = true;
    };
  }, [recordingId, showDiff, selected, previous]);

  return (
    <div className="split-h">
      <div className="pane-left">
        <div className="panel-header">
          <span>Snapshots ({snapshots.length})</span>
        </div>
        <div style={{ flex: 1, overflowY: "auto" }}>
          <table className="data-table">
            <thead>
              <tr>
                <th style={{ width: 52 }}>Seq</th>
                <th>Checkpoint</th>
              </tr>
            </thead>
            <tbody>
              {snapshots.map((s) => (
                <tr
                  key={s.seq}
                  className={s.seq === selectedSeq ? "selected" : ""}
                  style={{ cursor: "pointer" }}
                  onClick={() => setSelectedSeq(s.seq)}
                >
                  <td className="mono">#{s.seq}</td>
                  <td className="mono">{s.label}</td>
                </tr>
              ))}
            </tbody>
          </table>
          {snapshots.length === 0 && (
            <div className="empty-state">No snapshots recorded.</div>
          )}
        </div>
      </div>

      <div className="pane-fill">
        <div className="toolbar">
          <span className="mono">
            {selected ? `#${selected.seq} — ${selected.label}` : "No snapshot selected"}
          </span>
          <label
            style={{
              marginLeft: "auto",
              display: "inline-flex",
              alignItems: "center",
              gap: 6,
              cursor: "pointer",
            }}
          >
            <input
              type="checkbox"
              checked={showDiff}
              disabled={!previous}
              onChange={(e) => setShowDiff(e.target.checked)}
            />
            Diff vs previous {previous ? `(#${previous.seq})` : ""}
          </label>
        </div>

        <div style={{ flex: 1, overflow: "auto", padding: 8 }}>
          {!selected ? (
            <div className="empty-state">Select a snapshot to inspect state.</div>
          ) : showDiff && previous ? (
            diffRows.length === 0 ? (
              <div style={{ color: "var(--muted)" }}>No state changes vs #{previous.seq}.</div>
            ) : (
              <table className="data-table">
                <thead>
                  <tr>
                    <th>Path</th>
                    <th>Change</th>
                    <th>Before</th>
                    <th>After</th>
                  </tr>
                </thead>
                <tbody>
                  {diffRows.map((d, i) => (
                    <tr key={i}>
                      <td className="mono">{d.path}</td>
                      <td>
                        <span
                          style={{
                            color:
                              d.kind === "added"
                                ? "var(--ok)"
                                : d.kind === "removed"
                                  ? "var(--err)"
                                  : "var(--warn)",
                          }}
                        >
                          {d.kind}
                        </span>
                      </td>
                      <td className="mono" style={{ color: "var(--muted)" }}>
                        {d.before !== undefined ? JSON.stringify(d.before) : "—"}
                      </td>
                      <td className="mono">
                        {d.after !== undefined ? JSON.stringify(d.after) : "—"}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            )
          ) : (
            <JsonTree value={selected.state} rootKey="state" />
          )}
        </div>
      </div>
    </div>
  );
}
