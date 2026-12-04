# Chronos Architecture

Chronos separates core recording, storage, analysis, patching, replay, plugin execution, and adapter networking from the Tauri desktop shell and CLI.

```mermaid
flowchart LR
  Game["Instrumented Game / Keyhold"] -->|TCP JSONL 127.0.0.1:47821| Adapter["chronos-adapter"]
  Demo["In-Process Keyhold Demo"] -->|Instrumentation trait| Core["chronos-core Engine"]
  Adapter --> Recorder["chronos-recorder"]
  Adapter -->|decide| Patch["chronos-patch"]
  Core --> Recorder
  Core --> Patch
  Core --> Timeline["chronos-timeline"]
  Core --> Inspector["chronos-inspector"]
  Core --> Replay["chronos-replay"]
  Core --> Plugin["chronos-plugin (Wasmtime)"]
  Recorder -->|Batched TX| Storage["chronos-storage (SQLite WAL)"]
  Timeline --> Storage
  Replay --> Storage
  Plugin -->|annotations| Storage
  Core -->|Tauri IPC + events| Desktop["Chronos Desktop (React/TS)"]
  Core --> CLI["chronos-cli"]
```

## Workspace Crates

- **`chronos-protocol`**: Shared data structures (`Event`, `Snapshot`, `Recording`, `HookSpec`, `PatchRule`, `PluginManifest`) and wire protocol messages (`ClientMessage`, `ServerMessage`).
- **`chronos-storage`**: Synchronous SQLite persistence (`rusqlite` bundled, WAL mode, schema migrations, `.chronos.json` bundle export/import).
- **`chronos-recorder`**: Asynchronous `tokio` writer actor that assigns monotonic sequence numbers and microsecond timestamps, batches writes (50 events or 100 ms), and broadcasts live events.
- **`chronos-timeline`**: Parameterized SQL filtering (`text`, `kinds`, `name_prefix`, `interaction`, `seq_range`) and relational navigation (`parent`, `children`, `interaction`, prev/next same name).
- **`chronos-inspector`**: Deterministic layered behavior graph builder (`Causal` and `Sequence` edges) and recursive JSON state diffing.
- **`chronos-patch`**: `HookRegistry`, `PatchRule` validation against `HookSpec`, and priority-ordered rule evaluation (`override`, `add`, `multiply`).
- **`chronos-replay`**: Two distinct modes:
  - **Playback**: steps a cursor over recorded events with speed control and checkpoint seeking.
  - **Re-execution**: re-runs deterministic games (`Replayable`) from seed and recorded inputs under `Original` or `Current` patch sets, writing a new recording and reporting the first `Divergence`.
- **`chronos-plugin`**: Wasmtime WebAssembly sandbox with fuel limits (`10,000,000` per call), memory limits (`32 MiB`), SHA-256 verification, and strict import whitelisting (`chronos.log` only).
- **`chronos-adapter` & `chronos-adapter-sdk`**: Newline-delimited JSON TCP server and synchronous `std::net` client SDK.
- **`chronos-core`**: Coordinates all subsystems into a single `Engine` API consumed identically by `chronos-cli` and `chronos-desktop`.
- **`keyhold`**: Built-in deterministic text-adventure game used for integration testing, CLI demos, and interactive desktop inspection.
