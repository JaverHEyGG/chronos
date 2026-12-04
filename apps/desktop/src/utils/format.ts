import type { EventKind } from "../api/types";

export function formatUs(tsUs: number): string {
  if (tsUs < 1000) {
    return `${tsUs} us`;
  }
  const ms = tsUs / 1000;
  if (ms < 1000) {
    return `${ms.toFixed(2)} ms`;
  }
  return `${(ms / 1000).toFixed(3)} s`;
}

export function compactJson(value: unknown, maxLen = 72): string {
  if (value === undefined || value === null) return "";
  if (typeof value === "object" && !Array.isArray(value)) {
    const entries = Object.entries(value as Record<string, unknown>);
    if (entries.length === 0) return "";
    const parts = entries.map(([k, v]) => `${k}=${formatScalar(v)}`);
    const joined = parts.join(", ");
    return joined.length > maxLen ? `${joined.slice(0, maxLen - 3)}...` : joined;
  }
  const str = JSON.stringify(value);
  return str.length > maxLen ? `${str.slice(0, maxLen - 3)}...` : str;
}

function formatScalar(v: unknown): string {
  if (typeof v === "string") return `"${v}"`;
  if (typeof v === "number" || typeof v === "boolean") return String(v);
  if (v === null) return "null";
  return JSON.stringify(v);
}

export function parseQuickFilter(raw: string): {
  text?: string;
  kinds: EventKind[];
} {
  const tokens = raw.trim().split(/\s+/).filter(Boolean);
  const kinds: EventKind[] = [];
  const rest: string[] = [];
  const validKinds = new Set<string>([
    "input",
    "action",
    "check",
    "decision",
    "state_change",
    "patch_applied",
    "checkpoint",
    "log",
  ]);
  for (const tok of tokens) {
    if (tok.startsWith("kind:")) {
      const k = tok.slice(5);
      if (validKinds.has(k)) {
        kinds.push(k as EventKind);
        continue;
      }
    }
    rest.push(tok);
  }
  return {
    text: rest.length > 0 ? rest.join(" ") : undefined,
    kinds,
  };
}
