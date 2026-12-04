import { useEffect, useState } from "react";
import { Play, Square } from "lucide-react";
import type { DemoSessionInfo, Event } from "../api/types";
import { api } from "../api/client";
import { compactJson, formatUs } from "../utils/format";

interface DemoViewProps {
  onSessionEnded: (recordingId?: string) => void;
  onRecordingsChanged: () => void;
}

export function DemoView({
  onSessionEnded,
  onRecordingsChanged,
}: DemoViewProps) {
  const [seed, setSeed] = useState(7);
  const [record, setRecord] = useState(true);
  const [sessionName, setSessionName] = useState("Keyhold Demo");
  const [session, setSession] = useState<DemoSessionInfo | null>(null);
  const [logLines, setLogLines] = useState<string[]>([]);
  const [events, setEvents] = useState<Event[]>([]);
  const [command, setCommand] = useState("");
  const [history, setHistory] = useState<string[]>([]);
  const [histIdx, setHistIdx] = useState(-1);

  useEffect(() => {
    api.demoState().then(setSession).catch(console.error);
  }, []);

  async function handleStart() {
    const info = await api.demoStart(seed, record, sessionName);
    setSession(info);
    setEvents([]);
    setLogLines([
      `Started Keyhold session (seed ${info.seed}${info.recording_id ? `, recording ${info.recording_id.slice(0, 8)}` : ", unrecorded"}).`,
      "Goal: enter the vault and try 'open vault_chest' with and without the brass_key.",
    ]);
    onRecordingsChanged();
  }

  async function runCommand(cmd: string) {
    const trimmed = cmd.trim();
    if (!trimmed) return;
    const res = await api.demoStep(trimmed);
    setSession((prev) =>
      prev
        ? {
            ...prev,
            state: res.state,
            available_actions: res.available_actions,
            recording_id: res.recording_id,
          }
        : prev,
    );
    setLogLines((prev) => [...prev, `> ${trimmed}`, res.message]);
    if (res.new_events.length > 0) {
      setEvents((prev) => [...prev, ...res.new_events]);
    }
    setHistory((prev) => [trimmed, ...prev.slice(0, 30)]);
    setHistIdx(-1);
    setCommand("");
    onRecordingsChanged();
  }

  async function handleEnd() {
    const rec = await api.demoEnd();
    setSession({
      active: false,
      seed,
      available_actions: [],
    });
    onRecordingsChanged();
    if (rec) {
      onSessionEnded(rec.id);
    }
  }

  const st = session?.state;

  return (
    <div className="view-body">
      <div className="toolbar">
        <label style={{ display: "inline-flex", alignItems: "center", gap: 4 }}>
          <span style={{ color: "var(--muted)" }}>Seed:</span>
          <input
            type="number"
            value={seed}
            onChange={(e) => setSeed(Number(e.target.value) || 0)}
            style={{ width: 72 }}
          />
        </label>
        <input
          type="text"
          value={sessionName}
          onChange={(e) => setSessionName(e.target.value)}
          placeholder="Recording name"
          style={{ width: 170 }}
        />
        <label style={{ display: "inline-flex", alignItems: "center", gap: 4 }}>
          <input
            type="checkbox"
            checked={record}
            onChange={(e) => setRecord(e.target.checked)}
          />
          Record
        </label>
        <button className="primary" onClick={handleStart}>
          <Play size={13} /> New Session
        </button>
        <button disabled={!session?.active} onClick={handleEnd}>
          <Square size={13} /> End & Inspect
        </button>
        {session?.recording_id && (
          <span className="mono" style={{ marginLeft: "auto", color: "var(--muted)" }}>
            Recording: {session.recording_id.slice(0, 8)}...
          </span>
        )}
      </div>

      {!session?.active ? (
        <div className="empty-state">
          <div>
            <strong>Keyhold Interactive Demo</strong>
          </div>
          <div style={{ maxWidth: 480 }}>
            Start a new session to explore the courtyard, hall, and vault. Try
            opening <span className="mono">vault_chest</span> without the{" "}
            <span className="mono">brass_key</span>, inspect the recorded denial,
            then create a patch for <span className="mono">chest.can_open</span>{" "}
            and re-run.
          </div>
          <button className="primary" onClick={handleStart}>
            <Play size={13} /> Start Keyhold Session
          </button>
        </div>
      ) : (
        <div className="demo-grid">
          <div className="demo-game-col">
            <div className="demo-state-box">
              <div className="kv-block">
                <div className="kv-label">Room</div>
                <div className="mono">{st?.room ?? "-"}</div>
                <div style={{ fontSize: 11, color: "var(--muted)" }}>
                  Exits: {st?.exits.join(", ")}
                </div>
              </div>
              <div className="kv-block">
                <div className="kv-label">Inventory</div>
                <div className="mono">
                  {st && st.inventory.length > 0
                    ? st.inventory.map((i) => `${i.item}×${i.quantity}`).join(", ")
                    : "(empty)"}
                </div>
              </div>
              <div className="kv-block">
                <div className="kv-label">World</div>
                <div className="mono" style={{ fontSize: 11 }}>
                  vault_chest:{" "}
                  {st?.chests?.vault_chest?.opened ? "opened" : "locked"}
                </div>
                <div style={{ fontSize: 11, color: "var(--muted)" }}>
                  Items here:{" "}
                  {st?.room_items?.[st.room]?.join(", ") || "none"}
                </div>
              </div>
            </div>

            <div className="demo-log">
              {logLines.map((line, i) => (
                <div
                  key={i}
                  style={{
                    color: line.startsWith("> ") ? "var(--accent)" : "var(--text)",
                    marginBottom: 4,
                  }}
                >
                  {line}
                </div>
              ))}
            </div>

            <div className="demo-actions-bar">
              {session.available_actions.map((act) => (
                <button key={act} onClick={() => runCommand(act)}>
                  {act}
                </button>
              ))}
            </div>

            <form
              className="demo-input-row"
              onSubmit={(e) => {
                e.preventDefault();
                runCommand(command);
              }}
            >
              <input
                type="text"
                value={command}
                onChange={(e) => setCommand(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "ArrowUp" && history.length > 0) {
                    e.preventDefault();
                    const next = Math.min(history.length - 1, histIdx + 1);
                    setHistIdx(next);
                    setCommand(history[next]);
                  } else if (e.key === "ArrowDown") {
                    e.preventDefault();
                    const next = histIdx - 1;
                    if (next < 0) {
                      setHistIdx(-1);
                      setCommand("");
                    } else {
                      setHistIdx(next);
                      setCommand(history[next]);
                    }
                  }
                }}
                placeholder="Type command (e.g. go hall, open vault_chest)..."
                style={{ flex: 1 }}
              />
              <button type="submit" className="primary">
                Run
              </button>
            </form>
          </div>

          <div className="pane-fill">
            <div className="panel-header">
              <span>Live Session Events ({events.length})</span>
            </div>
            <div style={{ flex: 1, overflowY: "auto" }}>
              <table className="data-table">
                <thead>
                  <tr>
                    <th style={{ width: 44 }}>#</th>
                    <th style={{ width: 76 }}>Time</th>
                    <th style={{ width: 96 }}>Kind</th>
                    <th style={{ width: 150 }}>Event</th>
                    <th>Params / Result</th>
                  </tr>
                </thead>
                <tbody>
                  {events.map((ev) => (
                    <tr key={ev.seq}>
                      <td className="mono">{ev.seq}</td>
                      <td className="mono" style={{ color: "var(--muted)" }}>
                        {formatUs(ev.ts_us)}
                      </td>
                      <td>
                        <span className={`kind-badge kind-${ev.kind}`}>
                          {ev.kind}
                        </span>
                      </td>
                      <td className="mono">{ev.name}</td>
                      <td className="mono" style={{ color: "var(--muted)" }}>
                        {compactJson(ev.params, 48)}
                        {ev.result !== undefined
                          ? ` -> ${JSON.stringify(ev.result)}`
                          : ""}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
