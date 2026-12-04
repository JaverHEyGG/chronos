use std::collections::{BTreeMap, HashMap, HashSet};

use chronos_protocol::{Event, EventKind};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EdgeKind {
    Causal,
    Sequence,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphNode {
    pub seq: u64,
    pub name: String,
    pub kind: EventKind,
    pub label: String,
    pub depth: u32,
    pub lane: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphEdge {
    pub from: u64,
    pub to: u64,
    pub kind: EdgeKind,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BehaviorGraph {
    pub interaction: Option<u64>,
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdge>,
}

pub fn build_graph(events: &[Event], root_or_interaction: Option<u64>) -> BehaviorGraph {
    let target_interaction = root_or_interaction.or_else(|| {
        events
            .iter()
            .find(|e| e.kind == EventKind::Input)
            .map(|e| e.seq)
            .or_else(|| events.first().and_then(|e| e.interaction))
    });

    let mut selected: Vec<&Event> = match target_interaction {
        Some(target) => events
            .iter()
            .filter(|e| e.interaction == Some(target) || e.seq == target)
            .collect(),
        None => events.iter().collect(),
    };
    if selected.is_empty() && target_interaction.is_some() {
        selected = events
            .iter()
            .filter(|e| e.seq == target_interaction.unwrap() || e.parent == target_interaction)
            .collect();
    }
    selected.sort_by_key(|e| e.seq);

    let seq_set: HashSet<u64> = selected.iter().map(|e| e.seq).collect();
    let by_seq: HashMap<u64, &Event> = selected.iter().map(|e| (e.seq, *e)).collect();

    // Compute parent-chain depth safely (guarding against hypothetical cycles).
    let mut depths: HashMap<u64, u32> = HashMap::new();
    for ev in &selected {
        let mut d = 0u32;
        let mut cur = ev.parent;
        let mut seen = HashSet::new();
        while let Some(p) = cur {
            if !seq_set.contains(&p) || !seen.insert(p) {
                break;
            }
            d += 1;
            cur = by_seq.get(&p).and_then(|pe| pe.parent);
        }
        depths.insert(ev.seq, d);
    }

    // Assign lane = 0-based order within each depth level.
    let mut lane_counts: BTreeMap<u32, u32> = BTreeMap::new();
    let mut nodes = Vec::with_capacity(selected.len());
    for ev in &selected {
        let depth = depths[&ev.seq];
        let lane = *lane_counts.get(&depth).unwrap_or(&0);
        lane_counts.insert(depth, lane + 1);
        let label = match &ev.result {
            Some(r) => format!("{} -> {}", ev.name, compact_value(r)),
            None => ev.name.clone(),
        };
        nodes.push(GraphNode {
            seq: ev.seq,
            name: ev.name.clone(),
            kind: ev.kind,
            label,
            depth,
            lane,
        });
    }

    let mut edges = Vec::new();
    let mut siblings_by_parent: BTreeMap<Option<u64>, Vec<u64>> = BTreeMap::new();
    for ev in &selected {
        let parent_in_graph = ev.parent.filter(|p| seq_set.contains(p));
        if let Some(p) = parent_in_graph {
            edges.push(GraphEdge {
                from: p,
                to: ev.seq,
                kind: EdgeKind::Causal,
            });
        }
        siblings_by_parent
            .entry(parent_in_graph)
            .or_default()
            .push(ev.seq);
    }

    for siblings in siblings_by_parent.values() {
        for win in siblings.windows(2) {
            edges.push(GraphEdge {
                from: win[0],
                to: win[1],
                kind: EdgeKind::Sequence,
            });
        }
    }

    BehaviorGraph {
        interaction: target_interaction,
        nodes,
        edges,
    }
}

fn compact_value(v: &Value) -> String {
    let s = v.to_string();
    if s.len() > 28 {
        format!("{}...", &s[..25])
    } else {
        s
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiffKind {
    Added,
    Removed,
    Changed,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StateChange {
    pub path: String,
    pub kind: DiffKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<Value>,
}

pub fn diff(a: &Value, b: &Value) -> Vec<StateChange> {
    let mut out = Vec::new();
    diff_inner("", a, b, &mut out);
    out
}

fn diff_inner(prefix: &str, a: &Value, b: &Value, out: &mut Vec<StateChange>) {
    if a == b {
        return;
    }
    match (a, b) {
        (Value::Object(map_a), Value::Object(map_b)) => {
            let mut keys: Vec<&String> = map_a.keys().chain(map_b.keys()).collect();
            keys.sort();
            keys.dedup();
            for k in keys {
                let path = if prefix.is_empty() {
                    k.clone()
                } else {
                    format!("{prefix}.{k}")
                };
                match (map_a.get(k), map_b.get(k)) {
                    (Some(va), Some(vb)) => diff_inner(&path, va, vb, out),
                    (None, Some(vb)) => out.push(StateChange {
                        path,
                        kind: DiffKind::Added,
                        before: None,
                        after: Some(vb.clone()),
                    }),
                    (Some(va), None) => out.push(StateChange {
                        path,
                        kind: DiffKind::Removed,
                        before: Some(va.clone()),
                        after: None,
                    }),
                    (None, None) => {}
                }
            }
        }
        (Value::Array(arr_a), Value::Array(arr_b)) => {
            let max_len = arr_a.len().max(arr_b.len());
            for idx in 0..max_len {
                let path = format!("{prefix}[{idx}]");
                match (arr_a.get(idx), arr_b.get(idx)) {
                    (Some(va), Some(vb)) => diff_inner(&path, va, vb, out),
                    (None, Some(vb)) => out.push(StateChange {
                        path,
                        kind: DiffKind::Added,
                        before: None,
                        after: Some(vb.clone()),
                    }),
                    (Some(va), None) => out.push(StateChange {
                        path,
                        kind: DiffKind::Removed,
                        before: Some(va.clone()),
                        after: None,
                    }),
                    (None, None) => {}
                }
            }
        }
        _ => {
            let path = if prefix.is_empty() {
                "$".into()
            } else {
                prefix.to_string()
            };
            out.push(StateChange {
                path,
                kind: DiffKind::Changed,
                before: Some(a.clone()),
                after: Some(b.clone()),
            });
        }
    }
}
