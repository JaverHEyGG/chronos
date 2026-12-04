use chronos_inspector::{DiffKind, EdgeKind, build_graph, diff};
use chronos_protocol::{Event, EventKind};
use serde_json::{Map, json};

#[test]
fn builds_layered_graph_with_causal_and_sequence_edges() {
    let events = vec![
        Event {
            recording_id: "r".into(),
            seq: 1,
            ts_us: 10,
            kind: EventKind::Input,
            name: "input.command".into(),
            params: Map::new(),
            result: None,
            parent: None,
            interaction: Some(1),
            source: "keyhold".into(),
        },
        Event {
            recording_id: "r".into(),
            seq: 2,
            ts_us: 20,
            kind: EventKind::Action,
            name: "chest.interact".into(),
            params: Map::new(),
            result: None,
            parent: Some(1),
            interaction: Some(1),
            source: "keyhold".into(),
        },
        Event {
            recording_id: "r".into(),
            seq: 3,
            ts_us: 30,
            kind: EventKind::Check,
            name: "inventory.check".into(),
            params: Map::new(),
            result: Some(json!({"has": false})),
            parent: Some(2),
            interaction: Some(1),
            source: "keyhold".into(),
        },
        Event {
            recording_id: "r".into(),
            seq: 4,
            ts_us: 40,
            kind: EventKind::Decision,
            name: "chest.can_open".into(),
            params: Map::new(),
            result: Some(json!(false)),
            parent: Some(2),
            interaction: Some(1),
            source: "keyhold".into(),
        },
    ];

    let graph = build_graph(&events, Some(1));
    assert_eq!(graph.nodes.len(), 4);
    assert_eq!(graph.nodes[0].depth, 0);
    assert_eq!(graph.nodes[1].depth, 1);
    assert_eq!(graph.nodes[2].depth, 2);
    assert_eq!(graph.nodes[2].lane, 0);
    assert_eq!(graph.nodes[3].depth, 2);
    assert_eq!(graph.nodes[3].lane, 1);

    assert!(
        graph
            .edges
            .iter()
            .any(|e| e.from == 1 && e.to == 2 && e.kind == EdgeKind::Causal)
    );
    assert!(
        graph
            .edges
            .iter()
            .any(|e| e.from == 3 && e.to == 4 && e.kind == EdgeKind::Sequence)
    );
}

#[test]
fn diffs_nested_json_states() {
    let a = json!({
        "room": "hall",
        "inventory": ["brass_key"],
        "chests": { "vault_chest": { "opened": false } }
    });
    let b = json!({
        "room": "vault",
        "inventory": ["brass_key", "ruby"],
        "chests": { "vault_chest": { "opened": true } },
        "score": 10
    });

    let changes = diff(&a, &b);
    assert!(
        changes
            .iter()
            .any(|c| c.path == "room" && c.kind == DiffKind::Changed)
    );
    assert!(
        changes
            .iter()
            .any(|c| c.path == "inventory[1]" && c.kind == DiffKind::Added)
    );
    assert!(
        changes
            .iter()
            .any(|c| c.path == "chests.vault_chest.opened" && c.kind == DiffKind::Changed)
    );
    assert!(
        changes
            .iter()
            .any(|c| c.path == "score" && c.kind == DiffKind::Added)
    );
}
