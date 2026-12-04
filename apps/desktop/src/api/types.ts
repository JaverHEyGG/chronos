export type RecordingId = string;

export type EventKind =
  | "input"
  | "action"
  | "check"
  | "decision"
  | "state_change"
  | "patch_applied"
  | "checkpoint"
  | "log";

export type RecordingStatus = "recording" | "complete" | "aborted";

export type ValueType = "bool" | "int" | "float" | "string" | "json";

export interface Event {
  recording_id: RecordingId;
  seq: number;
  ts_us: number;
  kind: EventKind;
  name: string;
  params: Record<string, unknown>;
  result?: unknown;
  parent?: number;
  interaction?: number;
  source: string;
}

export interface Snapshot {
  recording_id: RecordingId;
  seq: number;
  label: string;
  state: unknown;
}

export interface Recording {
  id: RecordingId;
  name: string;
  game_id: string;
  game_name: string;
  adapter: string;
  created_at: string;
  ended_at?: string;
  status: RecordingStatus;
  event_count: number;
  seed?: number;
  replay_of?: RecordingId;
  deterministic: boolean;
  inputs: string[];
}

export interface FieldSpec {
  name: string;
  ty: ValueType;
  description: string;
}

export interface HookSpec {
  game_id?: string;
  name: string;
  description: string;
  context: FieldSpec[];
  result: ValueType;
}

export type ConditionOp =
  | "eq"
  | "ne"
  | "gt"
  | "gte"
  | "lt"
  | "lte"
  | "contains"
  | "exists"
  | "not_exists";

export interface PatchCondition {
  path: string;
  op: ConditionOp;
  value?: unknown;
}

export type PatchAction =
  | { type: "override"; value: unknown }
  | { type: "add"; value: number }
  | { type: "multiply"; value: number };

export interface PatchRule {
  id: string;
  name: string;
  description: string;
  enabled: boolean;
  priority: number;
  target: {
    game: string;
    hook: string;
  };
  conditions: PatchCondition[];
  action: PatchAction;
}

export interface PatchApplicationRecord {
  recording_id: string;
  recording_name: string;
  seq: number;
  ts_us: number;
  patch_id: string;
  patch_name: string;
  hook: string;
  before: unknown;
  after: unknown;
}

export interface EventFilter {
  text?: string;
  kinds?: EventKind[];
  name_prefix?: string;
  interaction?: number;
  seq_range?: [number, number];
  limit?: number;
  offset?: number;
}

export interface TimelinePage {
  events: Event[];
  total: number;
}

export interface RelatedEvents {
  event: Event;
  parent?: Event;
  children: Event[];
  interaction_root?: Event;
  interaction_events: Event[];
  prev_same_name?: Event;
  next_same_name?: Event;
}

export interface GraphNode {
  seq: number;
  name: string;
  kind: EventKind;
  label: string;
  depth: number;
  lane: number;
}

export interface GraphEdge {
  from: number;
  to: number;
  kind: "causal" | "sequence";
}

export interface BehaviorGraph {
  interaction?: number;
  nodes: GraphNode[];
  edges: GraphEdge[];
}

export interface StateChange {
  path: string;
  kind: "added" | "removed" | "changed";
  before?: unknown;
  after?: unknown;
}

export interface DemoSessionInfo {
  active: boolean;
  seed: number;
  recording_id?: RecordingId;
  state?: KeyholdState;
  available_actions: string[];
}

export interface KeyholdState {
  seed: number;
  step: number;
  room: string;
  exits: string[];
  inventory: { item: string; quantity: number }[];
  room_items: Record<string, string[]>;
  chests: Record<string, { id: string; required_key: string; opened: boolean }>;
}

export interface DemoStepResult {
  message: string;
  state: KeyholdState;
  available_actions: string[];
  new_events: Event[];
  recording_id?: RecordingId;
}

export type ReplayMode = "playback" | "re_execution";
export type PatchSetOption = "original" | "current";

export interface EventSummary {
  seq: number;
  kind: EventKind;
  name: string;
  params: Record<string, unknown>;
  result?: unknown;
}

export interface Divergence {
  first_seq: number;
  expected?: EventSummary;
  actual?: EventSummary;
}

export interface ReplayState {
  active: boolean;
  mode: ReplayMode;
  recording_id: RecordingId;
  target_recording_id?: RecordingId;
  cursor: number;
  total: number;
  playing: boolean;
  finished: boolean;
  speed: number;
  current_event?: Event;
  divergence?: Divergence;
}

export interface DiscoveredPlugin {
  id: string;
  name: string;
  version: string;
  api_version: number;
  description: string;
  sha256: string;
  source_dir: string;
  valid: boolean;
  error?: string;
}

export type AnnotationSeverity = "info" | "warning" | "error";

export interface PluginAnnotation {
  seq: number;
  severity: AnnotationSeverity;
  message: string;
}

export interface PluginRunReport {
  plugin_id: string;
  ok: boolean;
  annotations: PluginAnnotation[];
  logs: string[];
  error?: string;
}

export interface StoredAnnotation {
  recording_id: string;
  seq: number;
  plugin_id: string;
  severity: AnnotationSeverity;
  message: string;
}

export interface EngineStatus {
  version: string;
  db_path: string;
  adapter_addr: string;
  adapter_bound: boolean;
  adapter_error?: string;
  live_sessions: number;
  active_recording_id?: RecordingId;
}

export interface LiveEventNotice {
  recording_id: RecordingId;
  event: Event;
}
