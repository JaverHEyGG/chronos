# Godot Chest Test Scene for Chronos

Minimal Godot 4 test game demonstrating live behavior inspection and patching via Chronos's TCP adapter protocol (`127.0.0.1:47821`).

## Scenario

- There is a locked chest (`vault_chest`) and a required key (`vault_key`).
- `vault_key` exists in the room, sealed behind solid iron bars (`key_reachable = false`), so the player cannot pick it up.
- When interacting with `vault_chest`, the game queries the Chronos decision hook `player.has_key` with `default = false`.

## How to Test with Chronos

1. Launch **Chronos** (`chronos-desktop.exe`) or `chronos serve` (listening on `127.0.0.1:47821`).
2. Run this project in Godot 4 (`project.godot`).
3. Walk up to `vault_chest` (`WASD`/Arrows) and press `E` (or click **Open Chest [E]**) — it denies opening (`missing_key`).
4. In **Chronos**:
   - Select the live **Godot Chest Demo** recording in the sidebar.
   - In **Timeline**, click the `player.has_key` (`decision`) row.
   - Click **Create Patch** (already pre-filled for `godot_chest_demo.player.has_key` → `override: true`) and click **Save Patch**.
   - *(Alternatively, import `examples/patches/godot-always-has-key.chronos-patch.json`.)*
5. Switch back to the Godot window and press `E` / **Open Chest [E]** again — **no restart required**: `vault_chest` opens immediately and Chronos records `patch.applied` + `chest.opened`.
