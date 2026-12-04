import { useEffect, useMemo, useRef, useState } from "react";
import type {
  Event,
  EventKind,
  RelatedEvents,
  StoredAnnotation,
} from "../api/types";
import { api } from "../api/client";
import { compactJson, formatUs, parseQuickFilter } from "../utils/format";
import { JsonTree } from "./JsonTree";

const ALL_KINDS: EventKind[] = [
  "input",
  "action",
  "check",
  "decision",
  "state_change",
  "patch_applied",
  "checkpoint",
  "log",
];

const ROW_HEIGHT = 22;
const OVERSCAN = 12;

interface TimelineViewProps {
  recordingId: string;
  selectedSeq: number | null;
  onSelectSeq: (seq: number) => void;
  onOpenInGraph: (interaction?: number) => void;
  onCreatePatchFromDecision?: (event: Event) => void;
  refreshToken: number;
}

export function TimelineView({
  recordingId,
  selectedSeq,
  onSelectSeq,
  onOpenInGraph,
  onCreatePatchFromDecision,
  refreshToken,
}: TimelineViewProps) {
  const [filterText, setFilterText] = useState("");
  const [activeKinds, setActiveKinds] = useState<EventKind[]>([]);
  const [interactionOnly, setInteractionOnly] = useState<number | undefined>(
    undefined,
  );
  const [events, setEvents] = useState<Event[]>([]);
  const [total, setTotal] = useState(0);
  const [annotations, setAnnotations] = useState<StoredAnnotation[]>([]);
  const [related, setRelated] = useState<RelatedEvents | null>(null);
  const [scrollTop, setScrollTop] = useState(0);
  const [viewportHeight, setViewportHeight] = useState(400);
  const scrollRef = useRef<HTMLDivElement | null>(null);

  const annMap = useMemo(() => {
    const map = new Map<number, StoredAnnotation[]>();
    for (const a of annotations) {
      const list = map.get(a.seq) ?? [];
      list.push(a);
      map.set(a.seq, list);
    }
    return map;
  }, [annotations]);

  useEffect(() => {
    let cancelled = false;
    const parsed = parseQuickFilter(filterText);
    const mergedKinds =
      activeKinds.length > 0 ? activeKinds : parsed.kinds;

    api
      .queryEvents(recordingId, {
        text: parsed.text,
        kinds: mergedKinds,
        interaction: interactionOnly,
      })
      .then((page) => {
        if (!cancelled) {
          setEvents(page.events);
          setTotal(page.total);
        }
      })
      .catch(console.error);

    api
      .listAnnotations(recordingId)
      .then((list) => {
        if (!cancelled) setAnnotations(list);
      })
      .catch(console.error);

    return () => {
      cancelled = true;
    };
  }, [recordingId, filterText, activeKinds, interactionOnly, refreshToken]);

  useEffect(() => {
    const el = scrollRef.current;
    if (!el) return;
    const ro = new ResizeObserver(() => {
      setViewportHeight(el.clientHeight);
    });
    ro.observe(el);
    setViewportHeight(el.clientHeight);
    return () => ro.disconnect();
  }, []);

  useEffect(() => {
    if (selectedSeq === null) {
      setRelated(null);
      return;
    }
    let cancelled = false;
    api
      .relatedEvents(recordingId, selectedSeq)
      .then((res) => {
        if (!cancelled) setRelated(res);
      })
      .catch(() => {
        if (!cancelled) setRelated(null);
      });
    return () => {
      cancelled = true;
    };
  }, [recordingId, selectedSeq]);

  const selectedEvent = useMemo(
    () => events.find((e) => e.seq === selectedSeq) ?? related?.event ?? null,
    [events, selectedSeq, related],
  );

  function toggleKind(k: EventKind) {
    setActiveKinds((prev) =>
      prev.includes(k) ? prev.filter((x) => x !== k) : [...prev, k],
    );
  }

  function handleKeyDown(e: React.KeyboardEvent<HTMLDivElement>) {
    if (events.length === 0) return;
    const idx = events.findIndex((ev) => ev.seq === selectedSeq);
    if (e.key === "ArrowDown") {
      e.preventDefault();
      const next = idx < 0 ? 0 : Math.min(events.length - 1, idx + 1);
      onSelectSeq(events[next].seq);
      ensureVisible(next);
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      const prev = idx < 0 ? 0 : Math.max(0, idx - 1);
      onSelectSeq(events[prev].seq);
      ensureVisible(prev);
    }
  }

  function ensureVisible(index: number) {
    const el = scrollRef.current;
    if (!el) return;
    const top = index * ROW_HEIGHT;
    const bottom = top + ROW_HEIGHT;
    if (top < el.scrollTop) {
      el.scrollTop = top;
    } else if (bottom > el.scrollTop + el.clientHeight) {
      el.scrollTop = bottom - el.clientHeight;
    }
  }

  const startIdx = Math.max(0, Math.floor(scrollTop / ROW_HEIGHT) - OVERSCAN);
  const visibleCount = Math.ceil(viewportHeight / ROW_HEIGHT) + OVERSCAN * 2;
  const endIdx = Math.min(events.length, startIdx + visibleCount);
  const visibleEvents = events.slice(startIdx, endIdx);
  const topPad = startIdx * ROW_HEIGHT;
  const bottomPad = Math.max(0, (events.length - endIdx) * ROW_HEIGHT);

  return (
    <div className="timeline-split">
      <div className="toolbar">
        <input
          type="text"
          placeholder="Search name / params / result (or kind:decision)..."
          value={filterText}
          onChange={(e) => setFilterText(e.target.value)}
          style={{ width: 280 }}
        />
        {ALL_KINDS.map((k) => (
          <button
            key={k}
            className={`chip ${activeKinds.includes(k) ? "active" : ""}`}
            onClick={() => toggleKind(k)}
          >
            {k}
          </button>
        ))}
        {interactionOnly !== undefined && (
          <button
            className="chip active"
            onClick={() => setInteractionOnly(undefined)}
          >
            interaction #{interactionOnly} ×
          </button>
        )}
        <span style={{ marginLeft: "auto", color: "var(--muted)", fontSize: 11.5 }}>
          {events.length} / {total} events
        </span>
      </div>

      <div className="table-header">
        <div>#</div>
        <div>Time</div>
        <div>Kind</div>
        <div>Event</div>
        <div>Parameters</div>
        <div>Result</div>
        <div>Notes</div>
      </div>

      <div
        ref={scrollRef}
        className="vscroll"
        tabIndex={0}
        onScroll={(e) => setScrollTop(e.currentTarget.scrollTop)}
        onKeyDown={handleKeyDown}
      >
        <div style={{ height: topPad }} />
        {visibleEvents.map((ev) => {
          const anns = annMap.get(ev.seq);
          const noteText = anns ? anns.map((a) => a.message).join("; ") : "";
          const isSelected = ev.seq === selectedSeq;
          return (
            <div
              key={ev.seq}
              className={`timeline-row ${isSelected ? "selected" : ""}`}
              onClick={() => onSelectSeq(ev.seq)}
            >
              <div className="mono">{ev.seq}</div>
              <div className="mono" style={{ color: "var(--muted)" }}>
                {formatUs(ev.ts_us)}
              </div>
              <div>
                <span className={`kind-badge kind-${ev.kind}`}>{ev.kind}</span>
              </div>
              <div className="mono cell-ellipsis" title={ev.name}>
                {ev.name}
              </div>
              <div
                className="mono cell-ellipsis"
                style={{ color: "var(--muted)" }}
                title={JSON.stringify(ev.params)}
              >
                {compactJson(ev.params)}
              </div>
              <div
                className="mono cell-ellipsis"
                title={ev.result !== undefined ? JSON.stringify(ev.result) : ""}
              >
                {ev.result !== undefined ? compactJson(ev.result, 36) : ""}
              </div>
              <div
                className="cell-ellipsis"
                style={{
                  color: anns?.some((a) => a.severity === "warning")
                    ? "var(--warn)"
                    : "var(--accent)",
                }}
                title={noteText}
              >
                {noteText}
              </div>
            </div>
          );
        })}
        <div style={{ height: bottomPad }} />
      </div>

      <div className="detail-pane">
        <div className="detail-section">
          <div className="panel-header">
            <span>
              {selectedEvent
                ? `Event #${selectedEvent.seq} — ${selectedEvent.name}`
                : "Event Details"}
            </span>
            {selectedEvent && (
              <div className="panel-actions">
                {selectedEvent.interaction && (
                  <button
                    onClick={() => setInteractionOnly(selectedEvent.interaction)}
                  >
                    Scope #{selectedEvent.interaction}
                  </button>
                )}
                <button
                  onClick={() =>
                    onOpenInGraph(selectedEvent.interaction ?? selectedEvent.seq)
                  }
                >
                  Open in Graph
                </button>
                {selectedEvent.kind === "decision" && onCreatePatchFromDecision && (
                  <button
                    className="primary"
                    onClick={() => onCreatePatchFromDecision(selectedEvent)}
                  >
                    Create Patch
                  </button>
                )}
              </div>
            )}
          </div>
          <div className="detail-scroll">
            {selectedEvent ? (
              <JsonTree
                value={{
                  seq: selectedEvent.seq,
                  ts_us: selectedEvent.ts_us,
                  kind: selectedEvent.kind,
                  name: selectedEvent.name,
                  source: selectedEvent.source,
                  params: selectedEvent.params,
                  result: selectedEvent.result ?? null,
                }}
                rootKey={`#${selectedEvent.seq}`}
              />
            ) : (
              <div style={{ color: "var(--muted)" }}>
                Select an event row to inspect parameters and result.
              </div>
            )}
          </div>
        </div>

        <div className="detail-section">
          <div className="panel-header">
            <span>Related Events</span>
          </div>
          <div className="detail-scroll">
            {related ? (
              <div style={{ display: "flex", flexDirection: "column", gap: 3 }}>
                {related.parent && (
                  <div
                    className="related-row"
                    onClick={() => onSelectSeq(related.parent!.seq)}
                  >
                    <span style={{ color: "var(--muted)" }}>parent</span>
                    <span className="mono">
                      #{related.parent.seq} {related.parent.name}
                    </span>
                  </div>
                )}
                {related.interaction_root &&
                  related.interaction_root.seq !== related.event.seq && (
                    <div
                      className="related-row"
                      onClick={() => onSelectSeq(related.interaction_root!.seq)}
                    >
                      <span style={{ color: "var(--muted)" }}>interaction</span>
                      <span className="mono">
                        #{related.interaction_root.seq} {related.interaction_root.name}
                      </span>
                    </div>
                  )}
                {related.children.map((ch) => (
                  <div
                    key={ch.seq}
                    className="related-row"
                    onClick={() => onSelectSeq(ch.seq)}
                  >
                    <span style={{ color: "var(--muted)" }}>child</span>
                    <span className="mono">
                      #{ch.seq} {ch.name}
                    </span>
                  </div>
                ))}
                {related.prev_same_name && (
                  <div
                    className="related-row"
                    onClick={() => onSelectSeq(related.prev_same_name!.seq)}
                  >
                    <span style={{ color: "var(--muted)" }}>prev same</span>
                    <span className="mono">#{related.prev_same_name.seq}</span>
                  </div>
                )}
                {related.next_same_name && (
                  <div
                    className="related-row"
                    onClick={() => onSelectSeq(related.next_same_name!.seq)}
                  >
                    <span style={{ color: "var(--muted)" }}>next same</span>
                    <span className="mono">#{related.next_same_name.seq}</span>
                  </div>
                )}
              </div>
            ) : (
              <div style={{ color: "var(--muted)" }}>No event selected.</div>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}
