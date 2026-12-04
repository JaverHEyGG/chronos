export interface FlatJsonNode {
  id: string;
  key: string;
  depth: number;
  preview: string;
  expandable: boolean;
  valueType: "object" | "array" | "string" | "number" | "boolean" | "null";
}

export function flattenJsonTree(
  value: unknown,
  expanded: Set<string>,
  rootKey = "$",
): FlatJsonNode[] {
  const out: FlatJsonNode[] = [];

  function walk(val: unknown, key: string, id: string, depth: number) {
    if (val === null) {
      out.push({ id, key, depth, preview: "null", expandable: false, valueType: "null" });
      return;
    }
    if (Array.isArray(val)) {
      const isOpen = expanded.has(id);
      out.push({
        id,
        key,
        depth,
        preview: `[${val.length}]`,
        expandable: val.length > 0,
        valueType: "array",
      });
      if (isOpen) {
        val.forEach((item, idx) => walk(item, `[${idx}]`, `${id}[${idx}]`, depth + 1));
      }
      return;
    }
    if (typeof val === "object") {
      const entries = Object.entries(val as Record<string, unknown>);
      const isOpen = expanded.has(id);
      out.push({
        id,
        key,
        depth,
        preview: `{${entries.length}}`,
        expandable: entries.length > 0,
        valueType: "object",
      });
      if (isOpen) {
        for (const [k, v] of entries) {
          walk(v, k, `${id}.${k}`, depth + 1);
        }
      }
      return;
    }
    if (typeof val === "string") {
      out.push({
        id,
        key,
        depth,
        preview: `"${val}"`,
        expandable: false,
        valueType: "string",
      });
      return;
    }
    if (typeof val === "number") {
      out.push({
        id,
        key,
        depth,
        preview: String(val),
        expandable: false,
        valueType: "number",
      });
      return;
    }
    out.push({
      id,
      key,
      depth,
      preview: String(val),
      expandable: false,
      valueType: "boolean",
    });
  }

  walk(value, rootKey, rootKey, 0);
  return out;
}
