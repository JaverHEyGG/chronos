# Game Adapters & SDKs

## Support Matrix (v0.1.0)

| Target | Status | Notes |
| --- | --- | --- |
| **Keyhold** (built-in demo) | **Supported** | In-process and TCP (`keyhold --connect`) |
| **Rust SDK** (`chronos-adapter-sdk`) | **Implemented & Tested** | Sync `std::net` client (`ChronosClient`) |
| **Java SDK** (`sdk/java`) | **Implemented (Protocol Client)** | Zero-dependency Java 17+ `dev.chronos.adapter.ChronosClient` |
| **C# SDK** (`sdk/csharp`) | **Implemented & Tested** | .NET 8 `Chronos.Adapter` + xUnit tests + example |
| **Minecraft (Fabric)** | **Not yet implemented** | Architecture designed below; uses Java SDK |
| **Terraria (tModLoader)** | **Not yet implemented** | Architecture designed below; uses C# SDK |
| **C++ Native SDK** | **Not implemented** | Omitted in v0.1.0 until a C++-only engine target requires it |

Chronos **never** uses memory injection or anti-cheat bypasses. All integrations use official modding APIs or explicit instrumentation hooks and run exclusively in single-player or explicitly instrumented local test environments.

## Using the Protocol SDKs

### Rust (`crates/chronos-adapter-sdk`)
Connect with `ChronosClient::connect("127.0.0.1:47821", HelloConfig { ... })`, emit events via `event(...)`, record snapshots via `snapshot(...)`, and query patches via `decide(hook, context, default)`.

### Java (`sdk/java`)
```java
try (ChronosClient client = ChronosClient.connect(
        "127.0.0.1", 47821, game, adapter, caps, hooks, null)) {
    long cid = client.event(EventKind.ACTION, "chest.interact", params, null, null);
    boolean canOpen = client.decideBool("chest.can_open", ctx, false);
    client.snapshot(cid, "after interact", stateMap);
}
```
See [`sdk/java/examples/ChestProbe.java`](../sdk/java/examples/ChestProbe.java).

### C# (`sdk/csharp`)
```csharp
using var client = ChronosClient.Connect("127.0.0.1", 47821, hello);
var cid = client.EmitEvent(EventKinds.Action, "chest.interact", parameters);
bool canOpen = client.DecideBool("chest.can_open", context, false);
client.Snapshot(cid, "after interact", state);
client.Close();
```
See [`sdk/csharp/Chronos.Adapter.Example/Program.cs`](../sdk/csharp/Chronos.Adapter.Example/Program.cs).

## Planned Integration Designs (Not Yet Implemented)

### Minecraft Java Edition (Fabric Mod — Planned)
- **Entry point**: Single-player integrated server mod (`ClientModInitializer` / `ServerLifecycleEvents.SERVER_STARTED`).
- **Instrumentation**: Hook Fabric callbacks such as `UseBlockCallback` (recording `chest.interact`), `PlayerBlockBreakEvents`, and `LootTableEvents` on the logical server thread.
- **Decision hook**: Declare `minecraft:container.can_open` with context `{ block_id, has_lock_item, dimension, player_gamemode }` and call `ChronosClient.decideBool(...)` with a 500 ms fallback to vanilla behavior.
- **Safety**: Only activates when `!server.isDedicated()` (single-player integrated server).

### Terraria (tModLoader Mod — Planned)
- **Entry point**: `Mod` / `ModSystem` (`OnWorldLoad` / `OnWorldUnload`) referencing `Chronos.Adapter` (`net8.0`).
- **Instrumentation**: Override `GlobalTile.RightClick` / `Player.OpenChest` / `ModPlayer.PostUpdate` in single-player (`Main.netMode == NetmodeID.SinglePlayer`).
- **Decision hook**: Declare `terraria:chest.can_unlock` with context `{ chest_type, has_key, key_item }` and query `ChronosClient.DecideBool(...)`.
