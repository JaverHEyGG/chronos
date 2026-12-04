use chronos_protocol::{ClientMessage, EventKind, ServerMessage};

#[test]
fn protocol_fixtures_round_trip() {
    let raw = include_str!("../../../docs/protocol-fixtures.jsonl");
    let mut client_count = 0;
    let mut server_count = 0;

    for (idx, line) in raw.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let val: serde_json::Value = serde_json::from_str(trimmed)
            .unwrap_or_else(|e| panic!("line {} invalid json: {e}", idx + 1));
        let tag = val
            .get("type")
            .and_then(|v| v.as_str())
            .unwrap_or_else(|| panic!("line {} missing type", idx + 1));

        match tag {
            "hello" | "event" | "snapshot" | "decide" | "bye" => {
                let msg: ClientMessage = serde_json::from_str(trimmed)
                    .unwrap_or_else(|e| panic!("line {} c2s parse: {e}", idx + 1));
                let encoded = serde_json::to_string(&msg).unwrap();
                let decoded: ClientMessage = serde_json::from_str(&encoded).unwrap();
                assert_eq!(msg, decoded);
                client_count += 1;
            }
            "welcome" | "error" | "decision" => {
                let msg: ServerMessage = serde_json::from_str(trimmed)
                    .unwrap_or_else(|e| panic!("line {} s2c parse: {e}", idx + 1));
                let encoded = serde_json::to_string(&msg).unwrap();
                let decoded: ServerMessage = serde_json::from_str(&encoded).unwrap();
                assert_eq!(msg, decoded);
                server_count += 1;
            }
            other => panic!("unexpected tag {other} on line {}", idx + 1),
        }
    }

    assert_eq!(client_count, 6);
    assert_eq!(server_count, 3);
}

#[test]
fn event_kind_parse_round_trip() {
    let kinds = [
        EventKind::Input,
        EventKind::Action,
        EventKind::Check,
        EventKind::Decision,
        EventKind::StateChange,
        EventKind::PatchApplied,
        EventKind::Checkpoint,
        EventKind::Log,
    ];
    for k in kinds {
        assert_eq!(EventKind::parse(k.as_str()), Some(k));
    }
    assert_eq!(EventKind::parse("unknown"), None);
}
