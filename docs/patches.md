# Behavior Patches

Chronos patches customize single-player game decisions through **declared decision hooks** (`HookSpec`). Games explicitly ask Chronos for a decision at a hook point; Chronos never patches binaries or process memory.

## Rule Schema (`.chronos-patch.json`)

```json
{
  "id": "open-vault-without-key",
  "name": "Chest opens without key",
  "description": "Overrides chest.can_open for vault_chest.",
  "enabled": true,
  "priority": 10,
  "target": {
    "game": "keyhold",
    "hook": "chest.can_open"
  },
  "conditions": [
    {
      "path": "chest_id",
      "op": "eq",
      "value": "vault_chest"
    }
  ],
  "action": {
    "type": "override",
    "value": true
  }
}
```

## Condition Operators

`path` is a dot-separated path into the hook's `context` object.
- `eq`, `ne`: equality / inequality (numbers compare numerically; strings/bools compare strictly)
- `gt`, `gte`, `lt`, `lte`: numeric comparisons
- `contains`: substring match on strings or element membership on arrays
- `exists`, `not_exists`: checks whether `path` is present in `context`

## Actions & Evaluation Order

1. Enabled rules matching `target.game` and `target.hook` whose `conditions` all hold are sorted by `priority` descending (tie-broken by `id`).
2. Actions compose as follows:
   - `override`: replaces the current decision value and **stops** evaluating lower-priority rules for this call.
   - `add`: adds a numeric delta to `int`/`float` results and continues.
   - `multiply`: multiplies numeric results and continues.
3. Every evaluation emits a `decision` event (recording `context`, `default`, and final `result`) plus one `patch_applied` child event per rule that fired.

## Validation

Rules are validated against the registered `HookSpec` before saving:
- Target `(game, hook)` must exist in `HookRegistry`.
- Each condition's root field must exist in `HookSpec.context`.
- Action type must match `HookSpec.result` (`add`/`multiply` require `int`/`float`/`json`; `override` value type must match `bool`/`int`/`float`/`string`).
