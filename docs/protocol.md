# Chronos Adapter Wire Protocol (v1)

External game integrations communicate with Chronos over a local TCP socket (`127.0.0.1:47821` by default) using UTF-8 newline-delimited JSON (`\n`).

- **Protocol version**: `1`
- **Maximum line size**: `1 MiB` (`1,048,576` bytes)
- **Unknown message types or protocol versions != 1**: server sends `{"type":"error","message":"..."}` and closes the connection.
- **Canonical test fixtures**: [`docs/protocol-fixtures.jsonl`](./protocol-fixtures.jsonl) (verified by Rust, Java, and C# test suites).

## Client → Server Messages

### `hello`
Must be the first message on a connection. Registers game metadata, declared decision hooks, and optional deterministic seed.

```json
{"type":"hello","protocol":1,"game":{"id":"keyhold","name":"Keyhold","version":"0.1.0"},"adapter":{"name":"keyhold-tcp","version":"0.1.0"},"capabilities":["events","snapshots","decisions"],"hooks":[...],"seed":7}
```

### `event`
Records a runtime event. `cid` is a client-local 1-based integer; the server maps `cid` and `parent_cid` to persisted recording `seq` values.

```json
{"type":"event","cid":1,"kind":"input","name":"input.command","params":{"command":"open vault_chest"},"result":null,"parent_cid":null}
```

Supported `kind` values: `input`, `action`, `check`, `decision`, `state_change`, `patch_applied`, `checkpoint`, `log`.

### `snapshot`
Attaches a state snapshot captured after `after_cid`.

```json
{"type":"snapshot","after_cid":2,"label":"after #1: open vault_chest","state":{"room":"vault"}}
```

### `decide`
Queries Chronos's patch engine for an explicitly declared hook. Clients should apply a short read timeout (e.g., `500 ms`) and fall back to `default` if Chronos is unavailable or times out. Chronos automatically records a `decision` event and `patch_applied` child events when rules match.

```json
{"type":"decide","request_id":"req-1","hook":"chest.can_open","context":{"chest_id":"vault_chest","has_key":false},"default":false}
```

### `bye`
Cleanly closes the session and marks the recording `complete`. Disconnecting without `bye` marks the recording `aborted`.

```json
{"type":"bye"}
```

## Server → Client Messages

- `welcome`: `{"type":"welcome","session_id":"...","recording_id":"..."}`
- `decision`: `{"type":"decision","request_id":"req-1","value":true,"applied":[{"patch_id":"...","patch_name":"...","before":false,"after":true}]}`
- `error`: `{"type":"error","message":"..."}`
