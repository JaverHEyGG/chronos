import type { EngineStatus } from "../api/types";

interface AboutViewProps {
  status: EngineStatus | null;
}

export function AboutView({ status }: AboutViewProps) {
  return (
    <div className="view-body" style={{ padding: 16, gap: 14, overflowY: "auto" }}>
      <div>
        <h2 style={{ margin: "0 0 4px", fontSize: 15, fontWeight: 600 }}>
          Chronos v{status?.version ?? "0.1.0"}
        </h2>
        <div style={{ color: "var(--muted)" }}>
          Open-source single-player game behavior inspector, recorder, patch engine, and deterministic replay environment.
        </div>
      </div>

      <div className="kv-block" style={{ maxWidth: 680 }}>
        <div className="kv-label">Runtime Configuration</div>
        <div className="form-grid" style={{ gridTemplateColumns: "150px 1fr" }}>
          <span style={{ color: "var(--muted)" }}>SQLite Database</span>
          <span className="mono">{status?.db_path ?? "-"}</span>
          <span style={{ color: "var(--muted)" }}>TCP Adapter Endpoint</span>
          <span className="mono">
            {status?.adapter_addr ?? "-"}{" "}
            {status?.adapter_bound ? "(listening)" : `(unbound: ${status?.adapter_error ?? "unknown"})`}
          </span>
          <span style={{ color: "var(--muted)" }}>Live Sessions</span>
          <span className="mono">{status?.live_sessions ?? 0}</span>
          <span style={{ color: "var(--muted)" }}>Supported Games</span>
          <span>Keyhold (built-in deterministic demo); Java &amp; C# SDKs available for external adapters</span>
        </div>
      </div>

      <div className="kv-block" style={{ maxWidth: 680 }}>
        <div className="kv-label">Architecture Notes</div>
        <div style={{ color: "var(--muted)", lineHeight: 1.5 }}>
          • Patches operate strictly through declared game decision hooks (<span className="mono">chest.can_open</span>, <span className="mono">chest.loot_quantity</span>).<br />
          • Plugins execute as sandboxed WebAssembly modules in Wasmtime with fuel &amp; memory limits and an explicit import whitelist (<span className="mono">chronos.log</span> only).<br />
          • Playback visualizes stored event timelines; Re-execution runs deterministic simulations from seed + recorded inputs to detect behavior divergence.
        </div>
      </div>
    </div>
  );
}
