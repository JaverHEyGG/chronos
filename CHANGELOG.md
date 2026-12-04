# Changelog

All notable changes to Chronos are documented in this file.

## [0.1.0] - 2026-12-04

### Added
- **Core Engine (`chronos-core`)**: Lifecycle coordinator for storage, recorder, timeline, inspector, patches, replay, plugins, and TCP adapter server.
- **Protocol & Storage (`chronos-protocol`, `chronos-storage`)**: Typed event/snapshot/recording/hook/patch models, v1 JSONL wire protocol with shared fixtures, SQLite WAL persistence, and `.chronos.json` bundle export/import.
- **Recorder & Timeline (`chronos-recorder`, `chronos-timeline`)**: Batched async event writer with monotonic sequence/timestamp assignment, live event broadcast, SQL filter queries, and relational navigation.
- **Behavior & State Inspector (`chronos-inspector`)**: Layered causal/sequence graph layout and recursive JSON state diffing.
- **Patch Engine (`chronos-patch`)**: Hook-scoped behavior rules with `eq`/`ne`/`gt`/`gte`/`lt`/`lte`/`contains`/`exists`/`not_exists` conditions, `override`/`add`/`multiply` actions, validation against `HookSpec`, and `.chronos-patch.json` import/export.
- **Replay Engine (`chronos-replay`)**: Visual timeline playback with speed/checkpoint controls and deterministic re-execution with `Divergence` detection.
- **Plugin System (`chronos-plugin`, `plugins/interaction-audit`)**: Sandboxed Wasmtime WebAssembly plugin host with SHA-256 verification, import whitelisting, fuel/memory limits, and the `interaction-audit` example plugin.
- **Keyhold Demo (`keyhold`)**: Built-in deterministic text-adventure game playable in the desktop UI and as a standalone TCP-instrumented CLI binary.
- **Desktop Application (`apps/desktop`)**: Tauri 2 + React + TypeScript developer interface with Recordings sidebar, Timeline, Graph, State, Replay, Demo, Patches, Plugins, and About views.
- **CLI (`chronos-cli`)**: Headless `serve`, `list`, `events`, `record-demo`, `replay`, `patch`, and `plugins` commands.
- **Adapter SDKs (`chronos-adapter-sdk`, `sdk/java`, `sdk/csharp`)**: Protocol clients and tests in Rust, Java 17+, and .NET 8.
