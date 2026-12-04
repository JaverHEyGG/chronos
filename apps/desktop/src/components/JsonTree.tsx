import { useMemo, useState } from "react";
import { flattenJsonTree } from "../utils/jsonTree";

interface JsonTreeProps {
  value: unknown;
  rootKey?: string;
  defaultExpandRoot?: boolean;
}

export function JsonTree({
  value,
  rootKey = "$",
  defaultExpandRoot = true,
}: JsonTreeProps) {
  const [expanded, setExpanded] = useState<Set<string>>(() =>
    defaultExpandRoot ? new Set([rootKey]) : new Set(),
  );

  const nodes = useMemo(
    () => flattenJsonTree(value, expanded, rootKey),
    [value, expanded, rootKey],
  );

  function toggle(id: string) {
    setExpanded((prev) => {
      const next = new Set(prev);
      if (next.has(id)) {
        next.delete(id);
      } else {
        next.add(id);
      }
      return next;
    });
  }

  return (
    <div>
      {nodes.map((node) => (
        <div
          key={node.id}
          className="json-row"
          style={{ paddingLeft: `${node.depth * 14}px` }}
        >
          <span
            className="json-toggle"
            onClick={() => node.expandable && toggle(node.id)}
          >
            {node.expandable ? (expanded.has(node.id) ? "▾" : "▸") : " "}
          </span>
          <span className="json-key">{node.key}:</span>
          <span className={`json-${node.valueType}`}>{node.preview}</span>
        </div>
      ))}
    </div>
  );
}
