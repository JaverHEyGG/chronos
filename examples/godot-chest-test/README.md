# Vault of Iron (Godot 4 Example Game)

A self-contained 2D dungeon chamber built in Godot 4. Looking at the game itself, it behaves like an ordinary standalone RPG chamber—with silent background instrumentation for **Chronos** (`127.0.0.1:47821`).

## Scene

- **Vault Chest (`vault_chest`):** sits on a stone dais in the center of the chamber, sealed with an iron lock.
- **Unreachable Key (`vault_key`):** rests on a velvet pedestal inside an iron-barred cell on the right (`key_reachable = false`).
- **Controls:** `WASD` / Arrow keys to move, `E` / `Space` (or **Open Chest [E]**) to interact, `R` to reset the chest.

## Testing with Chronos

1. Launch **Chronos** (`chronos-desktop.exe`) and this Godot project (`scripts/play-godot-demo.ps1`).
2. Walk to the chest and press **`E`** — it shakes and stays locked.
3. In **Chronos**, select the live **`Vault of Iron`** recording → click **`player.has_key`** (`decision`) in **Timeline** → click **Create Patch** → **Save Patch** (or import `examples/patches/godot-always-has-key.chronos-patch.json`).
4. Press **`E`** in the game again — the chest unlocks smoothly with gold particles and awards `100 Gold`.
