import { useCallback, useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { open, save } from "@tauri-apps/plugin-dialog";
import {
  Activity,
  Download,
  Gamepad2,
  Info,
  Pencil,
  Puzzle,
  RefreshCw,
  Trash2,
  Upload,
  Wrench,
} from "lucide-react";
import type {
  EngineStatus,
  Event,
  LiveEventNotice,
  PatchRule,
  Recording,
  ReplayState,
} from "./api/types";
import { api } from "./api/client";
import { TimelineView } from "./components/TimelineView";
import { GraphView } from "./components/GraphView";
import { StateView } from "./components/StateView";
import { ReplayView } from "./components/ReplayView";
import { DemoView } from "./components/DemoView";
import { PatchesView } from "./components/PatchesView";
import { PluginsView } from "./components/PluginsView";
import { AboutView } from "./components/AboutView";

type Section = "recordings" | "demo" | "patches" | "plugins" | "about";
type RecordingTab = "timeline" | "graph" | "state" | "replay";

const INITIAL_REPLAY: ReplayState = {
  active: false,
  mode: "playback",
  recording_id: "",
  cursor: 0,
  total: 0,
  playing: false,
  finished: false,
  speed: 1,
};

export function App() {
  const [section, setSection] = useState<Section>("demo");
  const [tab, setTab] = useState<RecordingTab>("timeline");
  const [sideWidth, setSideWidth] = useState(260);
  const [recordings, setRecordings] = useState<Recording[]>([]);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [selectedSeq, setSelectedSeq] = useState<number | null>(null);
  const [graphInteraction, setGraphInteraction] = useState<number | undefined>(
    undefined,
  );
  const [status, setStatus] = useState<EngineStatus | null>(null);
  const [replayState, setReplayState] = useState<ReplayState>(INITIAL_REPLAY);
  const [refreshToken, setRefreshToken] = useState(0);
  const [pendingPatchDraft, setPendingPatchDraft] = useState<PatchRule | null>(
    null,
  );
  const [renamingId, setRenamingId] = useState<string | null>(null);
  const [renameText, setRenameText] = useState("");
  const throttleTimer = useRef<number | null>(null);

  const loadRecordings = useCallback(async () => {
    const list = await api.listRecordings();
    setRecordings(list);
    return list;
  }, []);

  useEffect(() => {
    loadRecordings().catch(console.error);
    api.engineStatus().then(setStatus).catch(console.error);
    api.replayState().then(setReplayState).catch(console.error);
  }, [loadRecordings]);

  useEffect(() => {
    const unsubs: Array<() => void> = [];
    listen<LiveEventNotice>("chronos://live-event", () => {
      if (throttleTimer.current === null) {
        throttleTimer.current = window.setTimeout(() => {
          throttleTimer.current = null;
          loadRecordings().catch(console.error);
          setRefreshToken((t) => t + 1);
        }, 300);
      }
    }).then((u) => unsubs.push(u));

    listen<ReplayState>("chronos://replay", (e) => {
      setReplayState(e.payload);
    }).then((u) => unsubs.push(u));

    listen<EngineStatus>("chronos://status", (e) => {
      setStatus(e.payload);
    }).then((u) => unsubs.push(u));

    return () => {
      unsubs.forEach((u) => u());
      if (throttleTimer.current !== null) {
        window.clearTimeout(throttleTimer.current);
      }
    };
  }, [loadRecordings]);

  const selectedRecording =
    recordings.find((r) => r.id === selectedId) ?? null;

  function openRecording(id: string, targetTab: RecordingTab = "timeline") {
    setSelectedId(id);
    setSelectedSeq(null);
    setGraphInteraction(undefined);
    setSection("recordings");
    setTab(targetTab);
  }

  async function handleImportRecording() {
    const file = await open({
      filters: [{ name: "Chronos Recording", extensions: ["json"] }],
      multiple: false,
    });
    if (typeof file === "string") {
      const id = await api.importRecordingFile(file);
      await loadRecordings();
      openRecording(id);
    }
  }

  async function handleExportRecording(id: string) {
    const file = await save({
      defaultPath: `${id}.chronos.json`,
      filters: [{ name: "Chronos Recording", extensions: ["json"] }],
    });
    if (file) {
      await api.exportRecordingFile(id, file);
    }
  }

  async function handleDeleteRecording(id: string) {
    await api.deleteRecording(id);
    if (selectedId === id) {
      setSelectedId(null);
    }
    await loadRecordings();
  }

  async function commitRename(id: string) {
    const trimmed = renameText.trim();
    setRenamingId(null);
    if (!trimmed) return;
    await api.renameRecording(id, trimmed);
    await loadRecordings();
  }

  function handleCreatePatchFromDecision(ev: Event) {
    const conditions = Object.entries(ev.params ?? {})
      .filter(([k, v]) => k !== "default" && v !== null && typeof v !== "object")
      .slice(0, 2)
      .map(([path, value]) => ({ path, op: "eq" as const, value }));

    const nextValue =
      typeof ev.result === "boolean"
        ? !ev.result
        : typeof ev.result === "number"
          ? ev.result
          : true;

    setPendingPatchDraft({
      id: "",
      name: `Override ${ev.name}`,
      description: `Created from event #${ev.seq}`,
      enabled: true,
      priority: 10,
      target: { game: ev.source || "keyhold", hook: ev.name },
      conditions,
      action: { type: "override", value: nextValue },
    });
    setSection("patches");
  }

  function startResize(e: React.MouseEvent) {
    e.preventDefault();
    const startX = e.clientX;
    const startW = sideWidth;
    function onMove(ev: MouseEvent) {
      const next = Math.max(190, Math.min(440, startW + (ev.clientX - startX)));
      setSideWidth(next);
    }
    function onUp() {
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("mouseup", onUp);
    }
    window.addEventListener("mousemove", onMove);
    window.addEventListener("mouseup", onUp);
  }

  const liveList = recordings.filter((r) => r.status === "recording");
  const recordedList = recordings.filter(
    (r) => r.status !== "recording" && !r.replay_of,
  );
  const replayList = recordings.filter(
    (r) => r.status !== "recording" && Boolean(r.replay_of),
  );

  function statusDotClass(r: Recording): string {
    if (r.status === "recording") return "warn";
    if (r.status === "complete") return "ok";
    return "err";
  }

  function renderGroup(title: string, list: Recording[]) {
    if (list.length === 0) return null;
    return (
      <div>
        <div className="group-label">{title}</div>
        {list.map((r) => (
          <div
            key={r.id}
            className={`rec-item ${r.id === selectedId && section === "recordings" ? "active" : ""}`}
            onClick={() => openRecording(r.id)}
          >
            <div className="rec-item-top">
              <span style={{ display: "inline-flex", alignItems: "center", gap: 6, minWidth: 0, flex: 1 }}>
                <span className={`status-dot ${statusDotClass(r)}`} />
                {renamingId === r.id ? (
                  <input
                    autoFocus
                    value={renameText}
                    onClick={(e) => e.stopPropagation()}
                    onChange={(e) => setRenameText(e.target.value)}
                    onBlur={() => commitRename(r.id).catch(console.error)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter") {
                        commitRename(r.id).catch(console.error);
                      } else if (e.key === "Escape") {
                        setRenamingId(null);
                      }
                    }}
                    style={{ width: "100%", padding: "1px 4px", fontSize: 12 }}
                  />
                ) : (
                  <span className="rec-item-name" title={r.name}>
                    {r.name}
                  </span>
                )}
              </span>
              <span className="mono" style={{ fontSize: 11, color: "var(--muted)" }}>
                {r.event_count}
              </span>
            </div>
            <div className="rec-item-meta">
              <span>{r.game_name}</span>
              <span className="panel-actions" onClick={(e) => e.stopPropagation()}>
                <button
                  className="icon-btn"
                  title="Rename recording"
                  onClick={() => {
                    setRenamingId(r.id);
                    setRenameText(r.name);
                  }}
                >
                  <Pencil size={11} />
                </button>
                <button
                  className="icon-btn"
                  title="Export recording"
                  onClick={() => handleExportRecording(r.id)}
                >
                  <Download size={11} />
                </button>
                <button
                  className="icon-btn danger"
                  title="Delete recording"
                  onClick={() => handleDeleteRecording(r.id)}
                >
                  <Trash2 size={11} />
                </button>
              </span>
            </div>
          </div>
        ))}
      </div>
    );
  }

  return (
    <div className="shell">
      <div className="workspace">
        <div className="activity-bar">
          <button
            className={`activity-btn ${section === "recordings" ? "active" : ""}`}
            title="Recordings"
            onClick={() => setSection("recordings")}
          >
            <Activity size={16} />
          </button>
          <button
            className={`activity-btn ${section === "demo" ? "active" : ""}`}
            title="Keyhold Demo"
            onClick={() => setSection("demo")}
          >
            <Gamepad2 size={16} />
          </button>
          <button
            className={`activity-btn ${section === "patches" ? "active" : ""}`}
            title="Behavior Patches"
            onClick={() => setSection("patches")}
          >
            <Wrench size={16} />
          </button>
          <button
            className={`activity-btn ${section === "plugins" ? "active" : ""}`}
            title="Plugins"
            onClick={() => setSection("plugins")}
          >
            <Puzzle size={16} />
          </button>
          <button
            className={`activity-btn ${section === "about" ? "active" : ""}`}
            title="About & Runtime"
            onClick={() => setSection("about")}
            style={{ marginTop: "auto", marginBottom: 4 }}
          >
            <Info size={16} />
          </button>
        </div>

        <div className="side-panel" style={{ width: sideWidth }}>
          <div className="panel-header">
            <span>Recordings</span>
            <div className="panel-actions">
              <button
                className="icon-btn"
                title="Import recording"
                onClick={handleImportRecording}
              >
                <Upload size={12} />
              </button>
              <button
                className="icon-btn"
                title="Refresh"
                onClick={() => loadRecordings()}
              >
                <RefreshCw size={12} />
              </button>
            </div>
          </div>
          <div className="recordings-scroll">
            {renderGroup("Live", liveList)}
            {renderGroup("Recorded", recordedList)}
            {renderGroup("Replays", replayList)}
            {recordings.length === 0 && (
              <div className="empty-state" style={{ fontSize: 11.5 }}>
                No recordings yet. Run the Keyhold Demo or connect an external adapter.
              </div>
            )}
          </div>
        </div>

        <div className="side-resizer" onMouseDown={startResize} />

        <div className="main-area">
          {section === "recordings" && (
            <>
              <div className="tab-strip">
                <div className="tabs">
                  <button
                    className={`tab-btn ${tab === "timeline" ? "active" : ""}`}
                    onClick={() => setTab("timeline")}
                  >
                    Timeline
                  </button>
                  <button
                    className={`tab-btn ${tab === "graph" ? "active" : ""}`}
                    onClick={() => setTab("graph")}
                  >
                    Graph
                  </button>
                  <button
                    className={`tab-btn ${tab === "state" ? "active" : ""}`}
                    onClick={() => setTab("state")}
                  >
                    State
                  </button>
                  <button
                    className={`tab-btn ${tab === "replay" ? "active" : ""}`}
                    onClick={() => setTab("replay")}
                  >
                    Replay
                  </button>
                </div>
                {selectedRecording && (
                  <div className="tab-meta">
                    <span>{selectedRecording.name}</span>
                    <span className="mono">{selectedRecording.adapter}</span>
                    {selectedRecording.seed !== undefined && (
                      <span className="mono">seed={selectedRecording.seed}</span>
                    )}
                  </div>
                )}
              </div>

              {!selectedRecording ? (
                <div className="empty-state">
                  Select a recording on the left, or open Keyhold Demo to capture a new session.
                </div>
              ) : tab === "timeline" ? (
                <TimelineView
                  recordingId={selectedRecording.id}
                  selectedSeq={selectedSeq}
                  onSelectSeq={setSelectedSeq}
                  onOpenInGraph={(inter) => {
                    setGraphInteraction(inter);
                    setTab("graph");
                  }}
                  onCreatePatchFromDecision={handleCreatePatchFromDecision}
                  refreshToken={refreshToken}
                />
              ) : tab === "graph" ? (
                <GraphView
                  recordingId={selectedRecording.id}
                  interaction={graphInteraction}
                  selectedSeq={selectedSeq}
                  onSelectSeq={setSelectedSeq}
                  onChangeInteraction={setGraphInteraction}
                  refreshToken={refreshToken}
                />
              ) : tab === "state" ? (
                <StateView
                  recordingId={selectedRecording.id}
                  refreshToken={refreshToken}
                />
              ) : (
                <ReplayView
                  recording={selectedRecording}
                  replayState={replayState}
                  onOpenRecording={(id) => openRecording(id, "timeline")}
                  onRecordingsChanged={() => loadRecordings().catch(console.error)}
                />
              )}
            </>
          )}

          {section === "demo" && (
            <DemoView
              onSessionEnded={(recId) => {
                loadRecordings().catch(console.error);
                if (recId) openRecording(recId, "timeline");
              }}
              onRecordingsChanged={() => {
                loadRecordings().catch(console.error);
                setRefreshToken((t) => t + 1);
              }}
            />
          )}

          {section === "patches" && (
            <PatchesView
              initialDraft={pendingPatchDraft}
              onConsumedDraft={() => setPendingPatchDraft(null)}
              onOpenRecording={(id) => openRecording(id, "timeline")}
              refreshToken={refreshToken}
            />
          )}

          {section === "plugins" && (
            <PluginsView
              recordings={recordings}
              onAnnotationsUpdated={() => setRefreshToken((t) => t + 1)}
            />
          )}

          {section === "about" && <AboutView status={status} />}
        </div>
      </div>

      <div className="status-bar">
        <div className="status-left">
          <span className="status-pill mono">
            <span
              className={`status-dot ${status?.adapter_bound ? "ok" : "err"}`}
            />
            {status?.adapter_addr || "127.0.0.1:47821"}{" "}
            {status?.adapter_bound ? "listening" : "unbound"}
          </span>
          <span className="status-pill">
            Sessions: <strong className="mono">{status?.live_sessions ?? 0}</strong>
          </span>
          {status?.active_recording_id && (
            <span className="status-pill" style={{ color: "var(--warn)" }}>
              ● Recording {status.active_recording_id.slice(0, 8)}
            </span>
          )}
        </div>
        <div className="status-right">
          <span className="mono">{status?.db_path ?? ""}</span>
          <span className="mono">Chronos v{status?.version ?? "0.1.0"}</span>
        </div>
      </div>
    </div>
  );
}
