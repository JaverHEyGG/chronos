# Keyhold Demo Walkthrough

**Keyhold** is a small deterministic text-adventure game included with Chronos to demonstrate the complete inspect → patch → verify workflow.

## World Layout

- `courtyard` (start) → exit: `hall`
- `hall` → exits: `courtyard`, `vault`; contains `brass_key`
- `vault` → exit: `hall`; contains `vault_chest` (requires `brass_key`; loot: seeded `gold` 20–60 + `ruby`)

## Step-by-Step Desktop Walkthrough

1. Launch Chronos and open the **Keyhold Demo** view (gamepad icon in the activity bar).
2. Leave **Record** checked, keep seed `7`, and click **New Session**.
3. Click or type: `go hall`, `go vault`, `open vault_chest`.
   - Keyhold denies opening `vault_chest` because you did not pick up `brass_key`.
4. Click **End & Inspect** to open the recording.
   - In **Timeline**, filter or inspect `chest.can_open` (`result: false`) and `chest.open_denied`.
   - Click **Open in Graph** to view the causal tree (`input.command` → `chest.interact` → `inventory.check`, `chest.can_open`, `chest.open_denied`).
   - Open **State** and toggle **Diff vs previous** to inspect world state transitions.
5. Switch to **Patches**, click **New Patch**, target `keyhold.chest.can_open`, condition `chest_id eq vault_chest`, action `override true`, and click **Save Patch**.
6. Return to **Keyhold Demo**, start a new recorded session, run `go hall`, `go vault`, `open vault_chest`:
   - `vault_chest` opens without the key and awards `gold` and `ruby`.
   - Timeline now shows `patch.applied` under `chest.can_open` and `chest.opened`.
7. Open the first (unpatched) recording's **Replay** tab, select **Re-execution** with **Current enabled patches**, and run it:
   - Chronos re-executes the original inputs with the active patch and reports the exact `Divergence` at `chest.can_open`.

## CLI Walkthrough

```bash
# 1. Record baseline without key
chronos record-demo --seed 7 --script examples/scripts/keyhold-no-key.txt --name "Baseline"

# 2. Import chest bypass patch
chronos patch import examples/patches/open-without-key.chronos-patch.json

# 3. Record again -> chest opens
chronos record-demo --seed 7 --script examples/scripts/keyhold-no-key.txt --name "Patched"

# 4. Deterministic re-execution of baseline with current patches -> reports divergence
chronos replay <baseline-recording-id> --patches current
```
