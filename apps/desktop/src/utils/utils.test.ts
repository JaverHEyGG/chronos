import { describe, expect, it } from "vitest";
import { compactJson, formatUs, parseQuickFilter } from "./format";
import { flattenJsonTree } from "./jsonTree";

describe("format utilities", () => {
  it("formats microseconds cleanly across scales", () => {
    expect(formatUs(450)).toBe("450 us");
    expect(formatUs(12500)).toBe("12.50 ms");
    expect(formatUs(2_500_000)).toBe("2.500 s");
  });

  it("compacts objects into key=value summaries", () => {
    expect(compactJson({ chest_id: "vault_chest", has_key: false })).toBe(
      'chest_id="vault_chest", has_key=false',
    );
    expect(compactJson({})).toBe("");
  });

  it("parses kind: tokens out of quick filter queries", () => {
    const parsed = parseQuickFilter("kind:decision vault_chest");
    expect(parsed.kinds).toEqual(["decision"]);
    expect(parsed.text).toBe("vault_chest");
  });
});

describe("flattenJsonTree", () => {
  it("expands only toggled nodes", () => {
    const data = { room: "vault", nested: { a: 1, b: true } };
    const collapsed = flattenJsonTree(data, new Set());
    expect(collapsed.length).toBe(1);
    expect(collapsed[0].preview).toBe("{2}");

    const openRoot = flattenJsonTree(data, new Set(["$"]));
    expect(openRoot.map((n) => n.key)).toEqual(["$", "room", "nested"]);

    const openAll = flattenJsonTree(data, new Set(["$", "$.nested"]));
    expect(openAll.map((n) => n.key)).toEqual(["$", "room", "nested", "a", "b"]);
  });
});
