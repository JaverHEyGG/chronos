import { useEffect, useState } from "react";
import { Pause, Play, SkipForward, Square } from "lucide-react";
import type {
  Event,
  PatchSetOption,
  Recording,
  ReplayMode,
  ReplayState,
  Snapshot,
} from "../api/types";
import { api } from "../api/client";
import { compactJson, formatUs } from "../utils/format";

const SPEEDS = [0.25, 0.5, 1, 2, 4, 8];

interface ReplayViewProps {
  recording: Recording;
  replayState: ReplayState;
  onOpenRecording: (id: string) => void;
  onRecordingsChanged: () => void;
}

export function ReplayView({
  recording,
  replayState,
  onOpenRecording,
  onRecordingsChanged,
}: ReplayViewProps) {
  const [mode, setMode] = useState<ReplayMode>("playback");
  const [patchSet, setPatchSet] = useState<PatchSetOption>("current");
  const [speed, setSpeed] = useState<number>(1);
  const [checkpoints, setCheckpoints] = useState<Snapshot[]>([]);
  const [streamEvents, setStreamEvents] = useState<Event[]>([]);
  const [err, setErr] = useState<string | null>(null);

  useEffect(() => {
    api.listSnapshots(recording.id).then(setCheckpoints).catch(console.error);
  }, [recording.id]);

  useEffect(() => {
    if (
      replayState.active &&
      replayState.recording_id === recording.id &&
      replayState.current_event
    ) {
      const ev = replayState.current_event;
      setStreamEvents((prev) => {
        if (prev.some((p) => p.seq === ev.seq && p.recording_id === ev.recording_id)) {
          return prev;
        }
        return [...prev, ev];
      });
    }
    if (replayState.finished && replayState.target_recording_id) {
      onRecordingsChanged();
    }
  }, [replayState, recording.id]);

  const isThisRecording =
    replayState.active && replayState.recording_id === recording.id;

  async function handleStart(autoPlay: boolean) {
    setErr(null);
    setStreamEvents([]);
    try {
      await api.replayStart(recording.id, mode, patchSet, speed, autoPlay);
    } catch (e) {
      setErr(String(e));
    }
  }

  async function handlePauseOrResume() {
    setErr(null);
    try {
      if (!isThisRecording) {
        await handleStart(true);
      } else if (replayState.playing) {
        await api.replayPause();
      } else {
        await api.replayResume();
      }
    } catch (e) {
      setErr(String(e));
    }
  }

  async function handleStep() {
    setErr(null);
    try {
      if (!isThisRecording) {
        await api.replayStart(recording.id, mode, patchSet, speed, false);
      }
      await api.replayStep();
    } catch (e) {
      setErr(String(e));
    }
  }

  async function handleSpeedChange(next: number) {
    setSpeed(next);
    if (isThisRecording) {
      await api.replaySetSpeed(next).catch((e) => setErr(String(e)));
    }
  }

  const pct =
    isThisRecording && replayState.total > 0
      ? Math.round((replayState.cursor / replayState.total) * 100)
      : 0;

  return (
    <div className="view-body">
      <div className="toolbar">
        <div className="segmented">
          <button
            className={mode === "playback" ? "active" : ""}
            onClick={() => setMode("playback")}
          >
            Playback
          </button>
          <button
            className={mode === "re_execution" ? "active" : ""}
            disabled={!recording.deterministic}
            title={
              recording.deterministic
                ? "Re-execute deterministic simulation"
                : "Recording is not deterministic"
            }
            onClick={() => setMode("re_execution")}
          >
            Re-execution
          </button>
        </div>

        {mode === "re_execution" && (
          <label style={{ display: "inline-flex", alignItems: "center", gap: 4 }}>
            <span style={{ color: "var(--muted)" }}>Patch set:</span>
            <select
              value={patchSet}
              onChange={(e) => setPatchSet(e.target.value as PatchSetOption)}
            >
              <option value="current">Current enabled patches</option>
              <option value="original">Original (no patches)</option>
            </select>
          </label>
        )}

        <button className="primary" onClick={handlePauseOrResume}>
          {isThisRecording && replayState.playing ? (
            <>
              <Pause size={13} /> Pause
            </>
          ) : (
            <>
              <Play size={13} /> {isThisRecording ? "Resume" : "Start"}
            </>
          )}
        </button>

        <button onClick={handleStep}>
          <SkipForward size={13} /> Step
        </button>

        <button
          disabled={!isThisRecording}
          onClick={() => api.replayStop().catch(console.error)}
        >
          <Square size={13} /> Stop
        </button>

        <label style={{ display: "inline-flex", alignItems: "center", gap: 4 }}>
          <span style={{ color: "var(--muted)" }}>Speed:</span>
          <select
            value={speed}
            onChange={(e) => handleSpeedChange(Number(e.target.value))}
          >
            {SPEEDS.map((s) => (
              <option key={s} value={s}>
                {s}x
              </option>
            ))}
          </select>
        </label>

        <span className="mono" style={{ marginLeft: "auto", color: "var(--muted)" }}>
          {isThisRecording
            ? `${replayState.cursor} / ${replayState.total} (${pct}%)`
            : `0 / ${recording.event_count}`}
        </span>
      </div>

      <div className={`banner ${mode === "playback" ? "info" : "reexec"}`}>
        {mode === "playback"
          ? "Playback — visualizing recorded data, nothing is executed."
          : "Re-execution — game simulation runs again deterministically from recorded seed and inputs, writing a new recording."}
      </div>

      {err && <div className="banner err">{err}</div>}

      <div style={{ height: 3, background: "var(--panel)", flexShrink: 0 }}>
        <div
          style={{
            height: "100%",
            width: `${pct}%`,
            background: "var(--accent)",
          }}
        />
      </div>

      <div className="split-h">
        <div className="pane-left">
          <div className="panel-header">
            <span>Checkpoints ({checkpoints.length})</span>
          </div>
          <div style={{ flex: 1, overflowY: "auto" }}>
            {checkpoints.map((cp) => (
              <div
                key={cp.seq}
                className="rec-item"
                onClick={() => {
                  if (mode === "playback" && isThisRecording) {
                    api.replaySeekCheckpoint(cp.seq).catch((e) => setErr(String(e)));
                  }
                }}
              >
                <div className="mono" style={{ fontSize: 11.5 }}>
                  #{cp.seq} — {cp.label}
                </div>
              </div>
            ))}
          </div>
        </div>

        <div className="pane-fill">
          {isThisRecording && replayState.target_recording_id && (
            <div className="toolbar">
              <span>Output recording:</span>
              <button
                onClick={() => onOpenRecording(replayState.target_recording_id!)}
              >
                Open {replayState.target_recording_id.slice(0, 8)}...
              </button>
            </div>
          )}

          {isThisRecording && replayState.divergence && (
            <div className="banner reexec" style={{ justifyContent: "space-between" }}>
              <div>
                <strong>Divergence at seq #{replayState.divergence.first_seq}</strong>
                {" — "}
                expected{" "}
                <span className="mono">
                  {replayState.divergence.expected?.name ?? "none"}=
                  {JSON.stringify(replayState.divergence.expected?.result ?? null)}
                </span>{" "}
                but got{" "}
                <span className="mono">
                  {replayState.divergence.actual?.name ?? "none"}=
                  {JSON.stringify(replayState.divergence.actual?.result ?? null)}
                </span>
              </div>
            </div>
          )}

          <div style={{ flex: 1, overflowY: "auto" }}>
            <table className="data-table">
              <thead>
                <tr>
                  <th style={{ width: 52 }}>#</th>
                  <th style={{ width: 84 }}>Time</th>
                  <th style={{ width: 104 }}>Kind</th>
                  <th style={{ width: 180 }}>Event</th>
                  <th>Details</th>
                </tr>
              </thead>
              <tbody>
                {streamEvents.map((ev) => (
                  <tr key={`${ev.recording_id}-${ev.seq}`}>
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
                      {compactJson(ev.params)}{" "}
                      {ev.result !== undefined
                        ? `=> ${JSON.stringify(ev.result)}`
                        : ""}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
            {streamEvents.length === 0 && (
              <div className="empty-state">
                Click Start or Step to begin {mode === "playback" ? "playback" : "re-execution"}.
              </div>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}
