import { invoke } from "@tauri-apps/api/core";
import type {
  BehaviorGraph,
  DemoSessionInfo,
  DemoStepResult,
  DiscoveredPlugin,
  EngineStatus,
  Event,
  EventFilter,
  HookSpec,
  PatchApplicationRecord,
  PatchRule,
  PatchSetOption,
  PluginRunReport,
  Recording,
  RecordingId,
  RelatedEvents,
  ReplayMode,
  ReplayState,
  Snapshot,
  StateChange,
  StoredAnnotation,
  TimelinePage,
} from "./types";

export const api = {
  engineStatus: () => invoke<EngineStatus>("engine_status"),

  listRecordings: () => invoke<Recording[]>("recordings_list"),
  getRecording: (id: string) => invoke<Recording>("recording_get", { id }),
  renameRecording: (id: string, name: string) =>
    invoke<void>("recording_rename", { id, name }),
  deleteRecording: (id: string) => invoke<void>("recording_delete", { id }),
  exportRecordingFile: (id: string, path: string) =>
    invoke<void>("recording_export_file", { id, path }),
  importRecordingFile: (path: string) =>
    invoke<RecordingId>("recording_import_file", { path }),

  queryEvents: (recordingId: string, filter: EventFilter) =>
    invoke<TimelinePage>("events_query", { recordingId, filter }),
  getEvent: (recordingId: string, seq: number) =>
    invoke<Event>("event_get", { recordingId, seq }),
  relatedEvents: (recordingId: string, seq: number) =>
    invoke<RelatedEvents>("events_related", { recordingId, seq }),

  behaviorGraph: (recordingId: string, rootOrInteraction?: number) =>
    invoke<BehaviorGraph>("behavior_graph", {
      recordingId,
      rootOrInteraction: rootOrInteraction ?? null,
    }),

  listSnapshots: (recordingId: string) =>
    invoke<Snapshot[]>("snapshots_list", { recordingId }),
  getSnapshot: (recordingId: string, seq: number) =>
    invoke<Snapshot>("snapshot_get", { recordingId, seq }),
  diffSnapshots: (recordingId: string, seqA: number, seqB: number) =>
    invoke<StateChange[]>("snapshots_diff", { recordingId, seqA, seqB }),

  demoStart: (seed: number, record: boolean, name?: string) =>
    invoke<DemoSessionInfo>("demo_start", { seed, record, name: name ?? null }),
  demoStep: (command: string) => invoke<DemoStepResult>("demo_step", { command }),
  demoState: () => invoke<DemoSessionInfo>("demo_state"),
  demoEnd: () => invoke<Recording | null>("demo_end"),

  replayStart: (
    recordingId: string,
    mode: ReplayMode,
    patchSet: PatchSetOption,
    speed: number,
    autoPlay: boolean,
  ) =>
    invoke<ReplayState>("replay_start", {
      recordingId,
      mode,
      patchSet,
      speed,
      autoPlay,
    }),
  replayPause: () => invoke<ReplayState>("replay_pause"),
  replayResume: () => invoke<ReplayState>("replay_resume"),
  replayStep: () => invoke<ReplayState>("replay_step"),
  replaySetSpeed: (speed: number) => invoke<ReplayState>("replay_set_speed", { speed }),
  replaySeekCheckpoint: (seq: number) =>
    invoke<ReplayState>("replay_seek_checkpoint", { seq }),
  replayStop: () => invoke<void>("replay_stop"),
  replayState: () => invoke<ReplayState>("replay_state"),

  listHooks: () => invoke<HookSpec[]>("hooks_list"),
  listPatches: () => invoke<PatchRule[]>("patches_list"),
  validatePatch: (rule: PatchRule) => invoke<string[]>("patch_validate", { rule }),
  savePatch: (rule: PatchRule) => invoke<PatchRule>("patch_save", { rule }),
  setPatchEnabled: (id: string, enabled: boolean) =>
    invoke<PatchRule>("patch_set_enabled", { id, enabled }),
  deletePatch: (id: string) => invoke<void>("patch_delete", { id }),
  importPatchesFile: (path: string) =>
    invoke<PatchRule[]>("patches_import_file", { path }),
  exportPatchesFile: (path: string) =>
    invoke<void>("patches_export_file", { path }),
  listPatchApplications: (limit = 200) =>
    invoke<PatchApplicationRecord[]>("patch_applications", { limit }),

  listPlugins: () => invoke<DiscoveredPlugin[]>("plugins_list"),
  reloadPlugins: () => invoke<DiscoveredPlugin[]>("plugins_reload"),
  runPlugin: (pluginId: string, recordingId: string) =>
    invoke<PluginRunReport>("plugin_run", { pluginId, recordingId }),
  listAnnotations: (recordingId: string) =>
    invoke<StoredAnnotation[]>("annotations_list", { recordingId }),
};
