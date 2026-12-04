import { useEffect, useMemo, useState } from "react";
import { open, save } from "@tauri-apps/plugin-dialog";
import { Download, Plus, Trash2, Upload } from "lucide-react";
import type {
  ConditionOp,
  HookSpec,
  PatchAction,
  PatchCondition,
  PatchRule,
  Recording,
} from "../api/types";
import { api } from "../api/client";

const OPS: ConditionOp[] = [
  "eq",
  "ne",
  "gt",
  "gte",
  "lt",
  "lte",
  "contains",
  "exists",
  "not_exists",
];

interface AppliedRow {
  recordingId: string;
  recordingName: string;
  seq: number;
  patchName: string;
  hook: string;
  before: unknown;
  after: unknown;
}

interface PatchesViewProps {
  recordings: Recording[];
  onOpenRecording: (id: string) => void;
}

export function PatchesView({ recordings, onOpenRecording }: PatchesViewProps) {
  const [hooks, setHooks] = useState<HookSpec[]>([]);
  const [patches, setPatches] = useState<PatchRule[]>([]);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [draft, setDraft] = useState<PatchRule | null>(null);
  const [validationErrors, setValidationErrors] = useState<string[]>([]);
  const [statusMsg, setStatusMsg] = useState<string | null>(null);
  const [applications, setApplications] = useState<AppliedRow[]>([]);

  async function refresh() {
    const [h, p] = await Promise.all([api.listHooks(), api.listPatches()]);
    setHooks(h);
    setPatches(p);
    await loadApplications(recordings);
  }

  async function loadApplications(recs: Recording[]) {
    const rows: AppliedRow[] = [];
    for (const r of recs) {
      try {
        const page = await api.queryEvents(r.id, { kinds: ["patch_applied"] });
        for (const ev of page.events) {
          rows.push({
            recordingId: r.id,
            recordingName: r.name,
            seq: ev.seq,
            patchName: String(ev.params?.patch_name ?? ""),
            hook: String(ev.params?.hook ?? ""),
            before: ev.params?.before,
            after: ev.params?.after,
          });
        }
      } catch {
        // Ignore deleted/inaccessible recording
      }
    }
    setApplications(rows);
  }

  useEffect(() => {
    refresh().catch(console.error);
  }, [recordings]);

  function startNewPatch() {
    const defaultHook = hooks[0];
    const game = defaultHook?.game_id ?? "keyhold";
    const hookName = defaultHook?.name ?? "chest.can_open";
    const firstField = defaultHook?.context[0]?.name ?? "chest_id";
    const defaultAction: PatchAction =
      defaultHook?.result === "bool"
        ? { type: "override", value: true }
        : defaultHook?.result === "int"
          ? { type: "override", value: 100 }
          : { type: "override", value: "" };

    const fresh: PatchRule = {
      id: "",
      name: "New behavior patch",
      description: "",
      enabled: true,
      priority: 10,
      target: { game, hook: hookName },
      conditions: [{ path: firstField, op: "eq", value: "vault_chest" }],
      action: defaultAction,
    };
    setSelectedId(null);
    setDraft(fresh);
    setValidationErrors([]);
    setStatusMsg(null);
  }

  function selectPatch(rule: PatchRule) {
    setSelectedId(rule.id);
    setDraft(structuredClone(rule));
    setValidationErrors([]);
    setStatusMsg(null);
  }

  const currentHook = useMemo(() => {
    if (!draft) return undefined;
    return hooks.find(
      (h) =>
        (h.game_id ?? "") === draft.target.game &&
        h.name === draft.target.hook,
    );
  }, [hooks, draft]);

  async function handleSave() {
    if (!draft) return;
    setStatusMsg(null);
    const toValidate: PatchRule = {
      ...draft,
      id: draft.id.trim() || "temp-validation-id",
    };
    const errs = await api.validatePatch(toValidate);
    setValidationErrors(errs);
    if (errs.length > 0) return;

    try {
      const saved = await api.savePatch(draft);
      setSelectedId(saved.id);
      setDraft(saved);
      setStatusMsg(`Saved patch '${saved.name}'`);
      await refresh();
    } catch (e) {
      setValidationErrors([String(e)]);
    }
  }

  async function handleToggle(rule: PatchRule) {
    await api.setPatchEnabled(rule.id, !rule.enabled);
    await refresh();
    if (draft && draft.id === rule.id) {
      setDraft({ ...draft, enabled: !rule.enabled });
    }
  }

  async function handleDelete(id: string) {
    await api.deletePatch(id);
    if (selectedId === id) {
      setSelectedId(null);
      setDraft(null);
    }
    await refresh();
  }

  async function handleImport() {
    const file = await open({
      filters: [{ name: "Chronos Patch", extensions: ["json"] }],
      multiple: false,
    });
    if (typeof file === "string") {
      try {
        const imported = await api.importPatchesFile(file);
        setStatusMsg(`Imported ${imported.length} patch(es)`);
        await refresh();
      } catch (e) {
        setValidationErrors([String(e)]);
      }
    }
  }

  async function handleExport() {
    const file = await save({
      defaultPath: "patches.chronos-patch.json",
      filters: [{ name: "Chronos Patch", extensions: ["json"] }],
    });
    if (file) {
      await api.exportPatchesFile(file);
      setStatusMsg(`Exported patches to ${file}`);
    }
  }

  function updateCondition(idx: number, patch: Partial<PatchCondition>) {
    if (!draft) return;
    const next = draft.conditions.map((c, i) =>
      i === idx ? { ...c, ...patch } : c,
    );
    setDraft({ ...draft, conditions: next });
  }

  function parseConditionValue(raw: string): unknown {
    if (raw === "true") return true;
    if (raw === "false") return false;
    if (raw === "null") return null;
    if (raw !== "" && !Number.isNaN(Number(raw))) return Number(raw);
    return raw;
  }

  return (
    <div className="view-body">
      <div className="toolbar">
        <button className="primary" onClick={startNewPatch}>
          <Plus size={13} /> New Patch
        </button>
        <button onClick={handleImport}>
          <Upload size={13} /> Import
        </button>
        <button onClick={handleExport}>
          <Download size={13} /> Export
        </button>
        {statusMsg && (
          <span style={{ color: "var(--ok)", marginLeft: 8 }}>{statusMsg}</span>
        )}
      </div>

      <div className="split-h">
        <div className="pane-fill" style={{ borderRight: "1px solid var(--border)" }}>
          <div className="panel-header">
            <span>Behavior Patches ({patches.length})</span>
          </div>
          <div style={{ flex: 1, overflowY: "auto" }}>
            <table className="data-table">
              <thead>
                <tr>
                  <th style={{ width: 34 }}>On</th>
                  <th>Name</th>
                  <th>Target Hook</th>
                  <th>Action</th>
                  <th style={{ width: 52 }}>Pri</th>
                  <th style={{ width: 42 }}>Hits</th>
                  <th style={{ width: 32 }} />
                </tr>
              </thead>
              <tbody>
                {patches.map((p) => {
                  const hits = applications.filter(
                    (a) => a.patchName === p.name,
                  ).length;
                  return (
                    <tr
                      key={p.id}
                      className={p.id === selectedId ? "selected" : ""}
                      style={{ cursor: "pointer" }}
                      onClick={() => selectPatch(p)}
                    >
                      <td onClick={(e) => e.stopPropagation()}>
                        <input
                          type="checkbox"
                          checked={p.enabled}
                          onChange={() => handleToggle(p)}
                        />
                      </td>
                      <td>{p.name}</td>
                      <td className="mono" style={{ color: "var(--muted)" }}>
                        {p.target.game}.{p.target.hook}
                      </td>
                      <td className="mono">
                        {p.action.type}: {JSON.stringify(p.action.value)}
                      </td>
                      <td className="mono">{p.priority}</td>
                      <td className="mono">{hits}</td>
                      <td onClick={(e) => e.stopPropagation()}>
                        <button
                          className="icon-btn danger"
                          title="Delete patch"
                          onClick={() => handleDelete(p.id)}
                        >
                          <Trash2 size={12} />
                        </button>
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>

          <div className="panel-header" style={{ borderTop: "1px solid var(--border)" }}>
            <span>Recorded Patch Applications ({applications.length})</span>
          </div>
          <div style={{ height: 170, overflowY: "auto" }}>
            <table className="data-table">
              <thead>
                <tr>
                  <th>Recording</th>
                  <th style={{ width: 52 }}>Seq</th>
                  <th>Patch</th>
                  <th>Hook</th>
                  <th>Result</th>
                </tr>
              </thead>
              <tbody>
                {applications.map((a, idx) => (
                  <tr
                    key={`${a.recordingId}-${a.seq}-${idx}`}
                    style={{ cursor: "pointer" }}
                    onClick={() => onOpenRecording(a.recordingId)}
                  >
                    <td>{a.recordingName}</td>
                    <td className="mono">#{a.seq}</td>
                    <td>{a.patchName}</td>
                    <td className="mono">{a.hook}</td>
                    <td className="mono">
                      {JSON.stringify(a.before)} → {JSON.stringify(a.after)}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </div>

        <div style={{ width: 420, flexShrink: 0, display: "flex", flexDirection: "column", background: "var(--panel)" }}>
          <div className="panel-header">
            <span>{draft ? (draft.id ? "Edit Patch" : "New Patch") : "Patch Editor"}</span>
          </div>
          <div style={{ flex: 1, overflowY: "auto", padding: 10 }}>
            {!draft ? (
              <div className="empty-state">
                Select a patch or click New Patch to edit rules.
              </div>
            ) : (
              <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
                <div className="form-grid">
                  <span>Name</span>
                  <input
                    value={draft.name}
                    onChange={(e) => setDraft({ ...draft, name: e.target.value })}
                  />
                  <span>Description</span>
                  <input
                    value={draft.description}
                    onChange={(e) =>
                      setDraft({ ...draft, description: e.target.value })
                    }
                  />
                  <span>Target Hook</span>
                  <select
                    value={`${draft.target.game}::${draft.target.hook}`}
                    onChange={(e) => {
                      const [game, hook] = e.target.value.split("::");
                      setDraft({ ...draft, target: { game, hook } });
                    }}
                  >
                    {hooks.map((h) => (
                      <option
                        key={`${h.game_id ?? ""}::${h.name}`}
                        value={`${h.game_id ?? ""}::${h.name}`}
                      >
                        {h.game_id ?? "unknown"}.{h.name} ({h.result})
                      </option>
                    ))}
                  </select>
                  <span>Priority</span>
                  <input
                    type="number"
                    value={draft.priority}
                    onChange={(e) =>
                      setDraft({ ...draft, priority: Number(e.target.value) || 0 })
                    }
                  />
                  <span>Enabled</span>
                  <label style={{ display: "inline-flex", alignItems: "center", gap: 6 }}>
                    <input
                      type="checkbox"
                      checked={draft.enabled}
                      onChange={(e) =>
                        setDraft({ ...draft, enabled: e.target.checked })
                      }
                    />
                    Active during live sessions & re-execution
                  </label>
                </div>

                <div>
                  <div
                    style={{
                      display: "flex",
                      justifyContent: "space-between",
                      alignItems: "center",
                      marginBottom: 4,
                    }}
                  >
                    <span style={{ color: "var(--muted)", fontWeight: 600 }}>
                      Conditions
                    </span>
                    <button
                      onClick={() =>
                        setDraft({
                          ...draft,
                          conditions: [
                            ...draft.conditions,
                            {
                              path: currentHook?.context[0]?.name ?? "chest_id",
                              op: "eq",
                              value: "",
                            },
                          ],
                        })
                      }
                    >
                      + Condition
                    </button>
                  </div>
                  <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
                    {draft.conditions.map((cond, idx) => (
                      <div key={idx} style={{ display: "flex", gap: 4 }}>
                        {currentHook && currentHook.context.length > 0 ? (
                          <select
                            value={cond.path}
                            onChange={(e) =>
                              updateCondition(idx, { path: e.target.value })
                            }
                            style={{ flex: 1 }}
                          >
                            {currentHook.context.map((f) => (
                              <option key={f.name} value={f.name}>
                                {f.name} ({f.ty})
                              </option>
                            ))}
                          </select>
                        ) : (
                          <input
                            value={cond.path}
                            onChange={(e) =>
                              updateCondition(idx, { path: e.target.value })
                            }
                            style={{ flex: 1 }}
                          />
                        )}
                        <select
                          value={cond.op}
                          onChange={(e) =>
                            updateCondition(idx, {
                              op: e.target.value as ConditionOp,
                            })
                          }
                        >
                          {OPS.map((op) => (
                            <option key={op} value={op}>
                              {op}
                            </option>
                          ))}
                        </select>
                        {cond.op !== "exists" && cond.op !== "not_exists" && (
                          <input
                            value={
                              cond.value === undefined ? "" : String(cond.value)
                            }
                            onChange={(e) =>
                              updateCondition(idx, {
                                value: parseConditionValue(e.target.value),
                              })
                            }
                            style={{ width: 110 }}
                          />
                        )}
                        <button
                          onClick={() =>
                            setDraft({
                              ...draft,
                              conditions: draft.conditions.filter((_, i) => i !== idx),
                            })
                          }
                        >
                          ×
                        </button>
                      </div>
                    ))}
                  </div>
                </div>

                <div>
                  <div style={{ color: "var(--muted)", fontWeight: 600, marginBottom: 4 }}>
                    Action {currentHook ? `(hook result: ${currentHook.result})` : ""}
                  </div>
                  <div style={{ display: "flex", gap: 6 }}>
                    <select
                      value={draft.action.type}
                      onChange={(e) => {
                        const ty = e.target.value as PatchAction["type"];
                        if (ty === "override") {
                          setDraft({
                            ...draft,
                            action: {
                              type: "override",
                              value: currentHook?.result === "bool" ? true : 0,
                            },
                          });
                        } else {
                          setDraft({ ...draft, action: { type: ty, value: 1 } });
                        }
                      }}
                    >
                      <option value="override">override</option>
                      <option value="add">add</option>
                      <option value="multiply">multiply</option>
                    </select>
                    {draft.action.type === "override" &&
                    currentHook?.result === "bool" ? (
                      <select
                        value={String(draft.action.value)}
                        onChange={(e) =>
                          setDraft({
                            ...draft,
                            action: {
                              type: "override",
                              value: e.target.value === "true",
                            },
                          })
                        }
                      >
                        <option value="true">true</option>
                        <option value="false">false</option>
                      </select>
                    ) : (
                      <input
                        value={String(draft.action.value)}
                        onChange={(e) => {
                          const raw = e.target.value;
                          if (draft.action.type === "override") {
                            setDraft({
                              ...draft,
                              action: {
                                type: "override",
                                value: parseConditionValue(raw),
                              },
                            });
                          } else {
                            setDraft({
                              ...draft,
                              action: {
                                type: draft.action.type,
                                value: Number(raw) || 0,
                              },
                            });
                          }
                        }}
                        style={{ flex: 1 }}
                      />
                    )}
                  </div>
                </div>

                {validationErrors.length > 0 && (
                  <div className="banner err" style={{ flexDirection: "column", alignItems: "flex-start" }}>
                    {validationErrors.map((err, i) => (
                      <div key={i}>• {err}</div>
                    ))}
                  </div>
                )}

                <div style={{ display: "flex", justifyContent: "flex-end", gap: 6 }}>
                  <button className="primary" onClick={handleSave}>
                    Save Patch
                  </button>
                </div>
              </div>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}
