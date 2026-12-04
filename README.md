<p align="center">
  <img src="branding/chronos.svg" alt="Chronos" width="72" height="72" />
</p>

<h1 align="center">Chronos</h1>

<p align="center">
  Open-source single-player game behavior inspector, execution timeline, patch engine, and deterministic replay platform.
</p>

> **Scope & Compatibility (v0.1.0)**  
> **Supported games:** Built-in **Keyhold** deterministic demo only (in-process and over TCP).  
> **Integration SDKs:** Rust (`chronos-adapter-sdk`), Java 17+ (`sdk/java`), and C#/.NET 8 (`sdk/csharp`) protocol clients are implemented and tested.  
> **Planned adapters (not yet implemented):** Minecraft (Fabric) and Terraria (tModLoader). Compatibility with those games is not claimed yet.  
> Chronos is strictly for single-player modding and experimentation; it does not implement anti-cheat bypasses, multiplayer cheating, or memory injection.

## Key Features

- **Recording & Storage**: Asynchronous batched event recorder (`chronos-recorder`) backed by SQLite WAL (`chronos-storage`) with `.chronos.json` bundle export/import.
- **Timeline**: Virtualized event table with chronological sequence/microsecond timestamps, text and `kind:` filtering, JSON tree inspection, and relational navigation (`parent`, `children`, `interaction`, prev/next same event).
- **Behavior & State Inspection**: Layered causal/sequence SVG interaction graph (`chronos-inspector`) and state snapshot browser with recursive JSON diffing.
- **Replay Engine**: Explicitly separates **Playback** (visualizing recorded events with speed/checkpoint controls) from **Re-execution** (re-running deterministic simulations from seed and recorded inputs to detect `Divergence`).
- **Behavior Patch Engine**: Hook-scoped rules evaluated at explicitly declared decision hooks (`chest.can_open`, `chest.loot_quantity`) with `override`, `add`, and `multiply` actions.
- **Sandboxed Wasm Plugins**: Wasmtime-hosted WebAssembly plugins (`chronos-plugin`) with SHA-256 verification, import whitelisting (`chronos.log` only), fuel limits, and memory limits, demonstrated by [`interaction-audit`](plugins/interaction-audit/src/lib.rs).
- **Desktop UI & CLI**: Restrained dark IDE desktop app built with Tauri 2 + React + TypeScript, plus the headless `chronos` CLI.

## Architecture

See [docs/architecture.md](docs/architecture.md) for the full subsystem breakdown, [docs/protocol.md](docs/protocol.md) for the TCP JSONL wire specification, [docs/patches.md](docs/patches.md), [docs/plugin-development.md](docs/plugin-development.md), and [docs/game-adapters.md](docs/game-adapters.md).

## Quick Start (Build from Source)

### Prerequisites

- **Rust** (stable, with `wasm32-unknown-unknown` target, `rustfmt`, `clippy`)
- **Node.js** 20+
- **Windows**: MSVC Build Tools + WebView2 (included on Windows 10/11)
- **Linux**: `libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libssl-dev build-essential`
- **Optional (SDKs)**: .NET 8 SDK (`sdk/csharp`), JDK 17+ (`sdk/java`)

### 1. Build the Example WebAssembly Plugin

```powershell
# Windows
powershell -ExecutionPolicy Bypass -File scripts/build-plugins.ps1
```

```bash
# Linux / macOS
./scripts/build-plugins.sh
```

### 2. Run the Desktop Application

```bash
cd apps/desktop
npm ci
npx tauri dev
```

To build release installers (`nsis` and `msi` on Windows; `deb` and `AppImage` on Linux):

```bash
cd apps/desktop
npx tauri build
```

### 3. CLI & Keyhold Walkthrough

See [docs/demo.md](docs/demo.md) for the full desktop and CLI walkthrough:

```bash
# Record Keyhold without picking up the key (chest access denied)
cargo run -p chronos-cli -- record-demo --seed 7 --script examples/scripts/keyhold-no-key.txt --name "Baseline"

# Import the example chest patch
cargo run -p chronos-cli -- patch import examples/patches/open-without-key.chronos-patch.json

# Record again (chest opens via patch.applied)
cargo run -p chronos-cli -- record-demo --seed 7 --script examples/scripts/keyhold-no-key.txt --name "Patched"

# Re-execute baseline with current patches to inspect divergence
cargo run -p chronos-cli -- list
cargo run -p chronos-cli -- replay <baseline-recording-id> --patches current
```

### 4. External TCP Mode

Start the adapter server in one terminal (`127.0.0.1:47821`):

```bash
cargo run -p chronos-cli -- serve
```

Connect the standalone `keyhold` game binary or SDK examples in another terminal:

```bash
cargo run -p keyhold -- --script examples/scripts/keyhold-no-key.txt
dotnet run --project sdk/csharp/Chronos.Adapter.Example
```

## Running Tests

```powershell
powershell -ExecutionPolicy Bypass -File scripts/verify.ps1
```

## License

[MIT](LICENSE) © 2026 Chronos contributors.
