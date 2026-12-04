import { useEffect, useState } from "react";
import { Play, RefreshCw } from "lucide-react";
import type { DiscoveredPlugin, PluginRunReport, Recording } from "../api/types";
import { api } from "../api/client";

interface PluginsViewProps {
  recordings: Recording[];
  onAnnotationsUpdated: () => void;
}

export function PluginsView({
  recordings,
  onAnnotationsUpdated,
}: PluginsViewProps) {
  const [plugins, setPlugins] = useState<DiscoveredPlugin[]>([]);
  const [targetRecording, setTargetRecording] = useState<string>("");
  const [report, setReport] = useState<PluginRunReport | null>(null);
  const [err, setErr] = useState<string | null>(null);

  async function refresh() {
    const list = await api.listPlugins();
    setPlugins(list);
  }

  useEffect(() => {
    refresh().catch(console.error);
  }, []);

  useEffect(() => {
    if (!targetRecording && recordings.length > 0) {
      setTargetRecording(recordings[0].id);
    }
  }, [recordings, targetRecording]);

  async function handleReload() {
    const list = await api.reloadPlugins();
    setPlugins(list);
  }

  async function handleRun(pluginId: string) {
    if (!targetRecording) return;
    setErr(null);
    try {
      const res = await api.runPlugin(pluginId, targetRecording);
      setReport(res);
      onAnnotationsUpdated();
    } catch (e) {
      setErr(String(e));
    }
  }

  async function handleRunAllValid() {
    if (!targetRecording) return;
    setErr(null);
    const validPlugins = plugins.filter((p) => p.valid);
    for (const p of validPlugins) {
      try {
        const res = await api.runPlugin(p.id, targetRecording);
        setReport(res);
      } catch (e) {
        setErr(String(e));
      }
    }
    onAnnotationsUpdated();
  }

  return (
    <div className="view-body">
      <div className="toolbar">
        <button onClick={handleReload}>
          <RefreshCw size={13} /> Reload Plugins
        </button>
        <button
          className="primary"
          disabled={!targetRecording || !plugins.some((p) => p.valid)}
          onClick={handleRunAllValid}
        >
          <Play size={13} /> Run All Valid
        </button>
        <label style={{ display: "inline-flex", alignItems: "center", gap: 6 }}>
          <span style={{ color: "var(--muted)" }}>Target recording:</span>
          <select
            value={targetRecording}
            onChange={(e) => setTargetRecording(e.target.value)}
            style={{ minWidth: 240 }}
          >
            {recordings.map((r) => (
              <option key={r.id} value={r.id}>
                {r.name} ({r.event_count} events)
              </option>
            ))}
          </select>
        </label>
      </div>

      {err && <div className="banner err">{err}</div>}

      <div style={{ flex: 1, overflowY: "auto" }}>
        <table className="data-table">
          <thead>
            <tr>
              <th>ID</th>
              <th>Name</th>
              <th style={{ width: 70 }}>Version</th>
              <th>Status</th>
              <th>SHA-256</th>
              <th>Source</th>
              <th style={{ width: 90 }}>Action</th>
            </tr>
          </thead>
          <tbody>
            {plugins.map((p) => (
              <tr key={`${p.id}-${p.source_dir}`}>
                <td className="mono">{p.id}</td>
                <td>{p.name || p.id}</td>
                <td className="mono">{p.version || "-"}</td>
                <td>
                  {p.valid ? (
                    <span style={{ color: "var(--ok)" }}>valid</span>
                  ) : (
                    <span style={{ color: "var(--err)" }} title={p.error}>
                      invalid: {p.error}
                    </span>
                  )}
                </td>
                <td className="mono" style={{ color: "var(--muted)" }}>
                  {p.sha256 ? p.sha256.slice(0, 12) : "-"}
                </td>
                <td className="mono" style={{ color: "var(--muted)" }}>
                  {p.source_dir}
                </td>
                <td>
                  <button
                    disabled={!p.valid || !targetRecording}
                    onClick={() => handleRun(p.id)}
                  >
                    <Play size={12} /> Run
                  </button>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
        {plugins.length === 0 && (
          <div className="empty-state">
            No plugins discovered in app data, bundled resources, or CHRONOS_PLUGIN_PATH.
          </div>
        )}
      </div>

      {report && (
        <div style={{ height: 220, borderTop: "1px solid var(--border)", display: "flex", flexDirection: "column" }}>
          <div className="panel-header">
            <span>
              Run Output: {report.plugin_id} ({report.ok ? "ok" : "failed"}) —{" "}
              {report.annotations.length} annotations
            </span>
          </div>
          {report.error && <div className="banner err">{report.error}</div>}
          <div style={{ flex: 1, overflowY: "auto" }}>
            <table className="data-table">
              <thead>
                <tr>
                  <th style={{ width: 60 }}>Seq</th>
                  <th style={{ width: 90 }}>Severity</th>
                  <th>Message</th>
                </tr>
              </thead>
              <tbody>
                {report.annotations.map((a, i) => (
                  <tr key={i}>
                    <td className="mono">#{a.seq}</td>
                    <td>
                      <span
                        style={{
                          color:
                            a.severity === "error"
                              ? "var(--err)"
                              : a.severity === "warning"
                                ? "var(--warn)"
                                : "var(--accent)",
                        }}
                      >
                        {a.severity}
                      </span>
                    </td>
                    <td>{a.message}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </div>
      )}
    </div>
  );
}
