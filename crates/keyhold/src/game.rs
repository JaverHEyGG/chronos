use std::collections::{BTreeMap, BTreeSet};

use chronos_protocol::{EventDraft, EventKind, FieldSpec, GameInfo, HookSpec, ValueType};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

pub const GAME_ID: &str = "keyhold";
pub const GAME_NAME: &str = "Keyhold";
pub const GAME_VERSION: &str = "0.1.0";

pub trait Instrumentation {
    fn event(&mut self, ev: EventDraft) -> u64;
    fn snapshot(&mut self, after_ref: u64, label: &str, state: Value);
    fn decide(
        &mut self,
        parent_ref: Option<u64>,
        hook: &str,
        context: Map<String, Value>,
        default: Value,
    ) -> Value;
}

pub struct NullInstrumentation {
    next_ref: u64,
}

impl NullInstrumentation {
    pub fn new() -> Self {
        Self { next_ref: 1 }
    }
}

impl Default for NullInstrumentation {
    fn default() -> Self {
        Self::new()
    }
}

impl Instrumentation for NullInstrumentation {
    fn event(&mut self, _ev: EventDraft) -> u64 {
        let r = self.next_ref;
        self.next_ref += 1;
        r
    }

    fn snapshot(&mut self, _after_ref: u64, _label: &str, _state: Value) {}

    fn decide(
        &mut self,
        _parent_ref: Option<u64>,
        _hook: &str,
        _context: Map<String, Value>,
        default: Value,
    ) -> Value {
        default
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StepOutcome {
    pub message: String,
    pub state: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ChestState {
    id: String,
    required_key: String,
    opened: bool,
}

#[derive(Debug, Clone)]
pub struct Game {
    seed: u64,
    rng_state: u64,
    step_count: u64,
    room: String,
    inventory: BTreeMap<String, u64>,
    room_items: BTreeMap<String, BTreeSet<String>>,
    chests: BTreeMap<String, ChestState>,
}

impl Game {
    pub fn info() -> GameInfo {
        GameInfo {
            id: GAME_ID.into(),
            name: GAME_NAME.into(),
            version: GAME_VERSION.into(),
        }
    }

    pub fn hooks() -> Vec<HookSpec> {
        vec![
            HookSpec {
                game_id: Some(GAME_ID.into()),
                name: "chest.can_open".into(),
                description: "Determines whether a locked chest can be opened by the player."
                    .into(),
                context: vec![
                    FieldSpec {
                        name: "chest_id".into(),
                        ty: ValueType::String,
                        description: "Identifier of the chest being opened".into(),
                    },
                    FieldSpec {
                        name: "required_key".into(),
                        ty: ValueType::String,
                        description: "Key item required by default".into(),
                    },
                    FieldSpec {
                        name: "has_key".into(),
                        ty: ValueType::Bool,
                        description: "Whether the player currently carries the required key".into(),
                    },
                    FieldSpec {
                        name: "player_room".into(),
                        ty: ValueType::String,
                        description: "Room where the player is standing".into(),
                    },
                ],
                result: ValueType::Bool,
            },
            HookSpec {
                game_id: Some(GAME_ID.into()),
                name: "chest.loot_quantity".into(),
                description: "Determines the quantity of an item awarded from an opened chest."
                    .into(),
                context: vec![
                    FieldSpec {
                        name: "chest_id".into(),
                        ty: ValueType::String,
                        description: "Identifier of the opened chest".into(),
                    },
                    FieldSpec {
                        name: "item".into(),
                        ty: ValueType::String,
                        description: "Loot item identifier".into(),
                    },
                    FieldSpec {
                        name: "base_quantity".into(),
                        ty: ValueType::Int,
                        description: "Base quantity rolled by the PRNG".into(),
                    },
                ],
                result: ValueType::Int,
            },
        ]
    }

    pub fn new(seed: u64) -> Self {
        let mut room_items: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        room_items.insert("courtyard".into(), BTreeSet::new());
        let mut hall_items = BTreeSet::new();
        hall_items.insert("brass_key".into());
        room_items.insert("hall".into(), hall_items);
        room_items.insert("vault".into(), BTreeSet::new());

        let mut chests = BTreeMap::new();
        chests.insert(
            "vault_chest".into(),
            ChestState {
                id: "vault_chest".into(),
                required_key: "brass_key".into(),
                opened: false,
            },
        );

        let initial_rng = if seed == 0 {
            0x9E37_79B9_7F4A_7C15
        } else {
            seed
        };
        Self {
            seed,
            rng_state: initial_rng,
            step_count: 0,
            room: "courtyard".into(),
            inventory: BTreeMap::new(),
            room_items,
            chests,
        }
    }

    fn next_u64(&mut self) -> u64 {
        let mut x = self.rng_state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng_state = x;
        x
    }

    pub fn room(&self) -> &str {
        &self.room
    }

    pub fn state(&self) -> Value {
        let inv: Vec<Value> = self
            .inventory
            .iter()
            .map(|(k, q)| json!({ "item": k, "quantity": q }))
            .collect();
        let rooms: BTreeMap<&str, Vec<&str>> = self
            .room_items
            .iter()
            .map(|(r, items)| (r.as_str(), items.iter().map(|s| s.as_str()).collect()))
            .collect();
        let chests: BTreeMap<&str, &ChestState> =
            self.chests.iter().map(|(k, v)| (k.as_str(), v)).collect();

        json!({
            "seed": self.seed,
            "step": self.step_count,
            "room": self.room,
            "exits": self.exits_for(&self.room),
            "inventory": inv,
            "room_items": rooms,
            "chests": chests,
        })
    }

    fn exits_for(&self, room: &str) -> Vec<&'static str> {
        match room {
            "courtyard" => vec!["hall"],
            "hall" => vec!["courtyard", "vault"],
            "vault" => vec!["hall"],
            _ => vec![],
        }
    }

    pub fn available_actions(&self) -> Vec<String> {
        let mut actions = vec!["look".to_string()];
        for exit in self.exits_for(&self.room) {
            actions.push(format!("go {exit}"));
        }
        if let Some(items) = self.room_items.get(&self.room) {
            for item in items {
                actions.push(format!("take {item}"));
            }
        }
        for item in self.inventory.keys() {
            actions.push(format!("drop {item}"));
        }
        if self.room == "vault"
            && let Some(chest) = self.chests.get("vault_chest")
            && !chest.opened
        {
            actions.push("open vault_chest".to_string());
        }
        actions.push("inventory".to_string());
        actions
    }

    pub fn step(&mut self, raw_cmd: &str, instr: &mut dyn Instrumentation) -> StepOutcome {
        let cmd = raw_cmd.trim();
        self.step_count += 1;
        let step_num = self.step_count;

        let mut input_params = Map::new();
        input_params.insert("command".into(), json!(cmd));
        input_params.insert("step".into(), json!(step_num));

        let parts: Vec<&str> = cmd.split_whitespace().collect();
        if parts.is_empty() {
            let log_ref = instr.event(EventDraft {
                kind: EventKind::Log,
                name: "command.empty".into(),
                params: input_params,
                result: Some(json!({"ok": false})),
                parent: None,
                interaction: None,
                source: Some(GAME_ID.into()),
            });
            let state = self.state();
            instr.snapshot(
                log_ref,
                &format!("after #{step_num}: (empty)"),
                state.clone(),
            );
            return StepOutcome {
                message: "Enter a command (look, go <room>, take <item>, drop <item>, open <chest>, inventory)."
                    .into(),
                state,
            };
        }

        let verb = parts[0].to_ascii_lowercase();
        let arg = parts.get(1).copied().unwrap_or("");
        let is_known = matches!(
            verb.as_str(),
            "look" | "go" | "take" | "drop" | "open" | "inventory"
        );

        if !is_known {
            input_params.insert("reason".into(), json!("unknown_command"));
            let ev_ref = instr.event(EventDraft {
                kind: EventKind::Log,
                name: "command.unknown".into(),
                params: input_params,
                result: Some(json!({"ok": false})),
                parent: None,
                interaction: None,
                source: Some(GAME_ID.into()),
            });
            let state = self.state();
            instr.snapshot(ev_ref, &format!("after #{step_num}: {cmd}"), state.clone());
            return StepOutcome {
                message: format!(
                    "Unknown command '{cmd}'. Try: look, go <room>, take <item>, drop <item>, open <chest>, inventory."
                ),
                state,
            };
        }

        let input_ref = instr.event(EventDraft {
            kind: EventKind::Input,
            name: "input.command".into(),
            params: input_params,
            result: None,
            parent: None,
            interaction: None,
            source: Some(GAME_ID.into()),
        });

        let mut last_ref = input_ref;
        let message = match verb.as_str() {
            "look" => {
                let mut p = Map::new();
                p.insert("room".into(), json!(self.room));
                last_ref = instr.event(EventDraft {
                    kind: EventKind::Action,
                    name: "room.look".into(),
                    params: p,
                    result: Some(json!({
                        "exits": self.exits_for(&self.room),
                        "items": self.room_items.get(&self.room),
                    })),
                    parent: Some(input_ref),
                    interaction: Some(input_ref),
                    source: Some(GAME_ID.into()),
                });
                self.describe_room()
            }
            "inventory" => {
                last_ref = instr.event(EventDraft {
                    kind: EventKind::Action,
                    name: "inventory.list".into(),
                    params: Map::new(),
                    result: Some(json!(self.inventory)),
                    parent: Some(input_ref),
                    interaction: Some(input_ref),
                    source: Some(GAME_ID.into()),
                });
                if self.inventory.is_empty() {
                    "Your inventory is empty.".into()
                } else {
                    let list: Vec<String> = self
                        .inventory
                        .iter()
                        .map(|(k, v)| format!("{k} x{v}"))
                        .collect();
                    format!("Inventory: {}", list.join(", "))
                }
            }
            "go" => {
                let mut p = Map::new();
                p.insert("from".into(), json!(self.room));
                p.insert("to".into(), json!(arg));
                let action_ref = instr.event(EventDraft {
                    kind: EventKind::Action,
                    name: "player.move".into(),
                    params: p,
                    result: None,
                    parent: Some(input_ref),
                    interaction: Some(input_ref),
                    source: Some(GAME_ID.into()),
                });
                let exits = self.exits_for(&self.room);
                if exits.contains(&arg) {
                    let prev = self.room.clone();
                    self.room = arg.to_string();
                    let mut sp = Map::new();
                    sp.insert("from".into(), json!(prev));
                    sp.insert("to".into(), json!(self.room));
                    last_ref = instr.event(EventDraft {
                        kind: EventKind::StateChange,
                        name: "player.room_changed".into(),
                        params: sp,
                        result: Some(json!({"room": self.room})),
                        parent: Some(action_ref),
                        interaction: Some(input_ref),
                        source: Some(GAME_ID.into()),
                    });
                    format!("Moved to {}.\n{}", self.room, self.describe_room())
                } else {
                    let mut ep = Map::new();
                    ep.insert("target".into(), json!(arg));
                    ep.insert("valid_exits".into(), json!(exits));
                    last_ref = instr.event(EventDraft {
                        kind: EventKind::Check,
                        name: "room.exit_check".into(),
                        params: ep,
                        result: Some(json!({"ok": false})),
                        parent: Some(action_ref),
                        interaction: Some(input_ref),
                        source: Some(GAME_ID.into()),
                    });
                    format!(
                        "Cannot go to '{arg}' from {}. Exits: {}",
                        self.room,
                        exits.join(", ")
                    )
                }
            }
            "take" => {
                let mut p = Map::new();
                p.insert("item".into(), json!(arg));
                p.insert("room".into(), json!(self.room));
                let action_ref = instr.event(EventDraft {
                    kind: EventKind::Action,
                    name: "item.take".into(),
                    params: p,
                    result: None,
                    parent: Some(input_ref),
                    interaction: Some(input_ref),
                    source: Some(GAME_ID.into()),
                });
                let taken = self
                    .room_items
                    .get_mut(&self.room)
                    .map(|set| set.remove(arg))
                    .unwrap_or(false);
                if taken {
                    *self.inventory.entry(arg.to_string()).or_insert(0) += 1;
                    let mut sp = Map::new();
                    sp.insert("item".into(), json!(arg));
                    sp.insert("quantity".into(), json!(1));
                    last_ref = instr.event(EventDraft {
                        kind: EventKind::StateChange,
                        name: "inventory.add".into(),
                        params: sp,
                        result: Some(json!({"new_quantity": self.inventory[arg]})),
                        parent: Some(action_ref),
                        interaction: Some(input_ref),
                        source: Some(GAME_ID.into()),
                    });
                    format!("Picked up {arg}.")
                } else {
                    let mut cp = Map::new();
                    cp.insert("item".into(), json!(arg));
                    last_ref = instr.event(EventDraft {
                        kind: EventKind::Check,
                        name: "room.item_check".into(),
                        params: cp,
                        result: Some(json!({"present": false})),
                        parent: Some(action_ref),
                        interaction: Some(input_ref),
                        source: Some(GAME_ID.into()),
                    });
                    format!("There is no '{arg}' in {}.", self.room)
                }
            }
            "drop" => {
                let mut p = Map::new();
                p.insert("item".into(), json!(arg));
                p.insert("room".into(), json!(self.room));
                let action_ref = instr.event(EventDraft {
                    kind: EventKind::Action,
                    name: "item.drop".into(),
                    params: p,
                    result: None,
                    parent: Some(input_ref),
                    interaction: Some(input_ref),
                    source: Some(GAME_ID.into()),
                });
                let has = self.inventory.get(arg).copied().unwrap_or(0) > 0;
                if has {
                    let entry = self.inventory.get_mut(arg).unwrap();
                    *entry -= 1;
                    if *entry == 0 {
                        self.inventory.remove(arg);
                    }
                    self.room_items
                        .entry(self.room.clone())
                        .or_default()
                        .insert(arg.to_string());
                    let mut sp = Map::new();
                    sp.insert("item".into(), json!(arg));
                    last_ref = instr.event(EventDraft {
                        kind: EventKind::StateChange,
                        name: "inventory.remove".into(),
                        params: sp,
                        result: Some(json!({"dropped_in": self.room})),
                        parent: Some(action_ref),
                        interaction: Some(input_ref),
                        source: Some(GAME_ID.into()),
                    });
                    format!("Dropped {arg} in {}.", self.room)
                } else {
                    last_ref = instr.event(EventDraft {
                        kind: EventKind::Check,
                        name: "inventory.check".into(),
                        params: {
                            let mut m = Map::new();
                            m.insert("item".into(), json!(arg));
                            m
                        },
                        result: Some(json!({"has": false})),
                        parent: Some(action_ref),
                        interaction: Some(input_ref),
                        source: Some(GAME_ID.into()),
                    });
                    format!("You do not have '{arg}'.")
                }
            }
            "open" => self.handle_open(arg, input_ref, instr, &mut last_ref),
            _ => unreachable!(),
        };

        let state = self.state();
        instr.snapshot(
            last_ref,
            &format!("after #{step_num}: {cmd}"),
            state.clone(),
        );
        StepOutcome { message, state }
    }

    fn handle_open(
        &mut self,
        chest_id: &str,
        input_ref: u64,
        instr: &mut dyn Instrumentation,
        last_ref: &mut u64,
    ) -> String {
        let mut interact_params = Map::new();
        interact_params.insert("chest_id".into(), json!(chest_id));
        interact_params.insert("room".into(), json!(self.room));
        let interact_ref = instr.event(EventDraft {
            kind: EventKind::Action,
            name: "chest.interact".into(),
            params: interact_params,
            result: None,
            parent: Some(input_ref),
            interaction: Some(input_ref),
            source: Some(GAME_ID.into()),
        });
        *last_ref = interact_ref;

        if self.room != "vault" || chest_id != "vault_chest" {
            let mut p = Map::new();
            p.insert("chest_id".into(), json!(chest_id));
            p.insert("room".into(), json!(self.room));
            *last_ref = instr.event(EventDraft {
                kind: EventKind::Check,
                name: "chest.present_check".into(),
                params: p,
                result: Some(json!({"found": false})),
                parent: Some(interact_ref),
                interaction: Some(input_ref),
                source: Some(GAME_ID.into()),
            });
            return format!("No chest '{chest_id}' here.");
        }

        let (required_key, already_opened) = {
            let c = &self.chests["vault_chest"];
            (c.required_key.clone(), c.opened)
        };
        if already_opened {
            *last_ref = instr.event(EventDraft {
                kind: EventKind::Check,
                name: "chest.opened_check".into(),
                params: {
                    let mut m = Map::new();
                    m.insert("chest_id".into(), json!(chest_id));
                    m
                },
                result: Some(json!({"already_opened": true})),
                parent: Some(interact_ref),
                interaction: Some(input_ref),
                source: Some(GAME_ID.into()),
            });
            return "vault_chest is already open and empty.".into();
        }

        let has_key = self.inventory.get(&required_key).copied().unwrap_or(0) > 0;
        let mut check_params = Map::new();
        check_params.insert("item".into(), json!(required_key));
        *last_ref = instr.event(EventDraft {
            kind: EventKind::Check,
            name: "inventory.check".into(),
            params: check_params,
            result: Some(json!({ "has": has_key })),
            parent: Some(interact_ref),
            interaction: Some(input_ref),
            source: Some(GAME_ID.into()),
        });

        let mut dec_ctx = Map::new();
        dec_ctx.insert("chest_id".into(), json!(chest_id));
        dec_ctx.insert("required_key".into(), json!(required_key));
        dec_ctx.insert("has_key".into(), json!(has_key));
        dec_ctx.insert("player_room".into(), json!(self.room));

        let can_open = instr
            .decide(
                Some(interact_ref),
                "chest.can_open",
                dec_ctx,
                Value::Bool(has_key),
            )
            .as_bool()
            .unwrap_or(has_key);

        if !can_open {
            let mut denied_params = Map::new();
            denied_params.insert("chest_id".into(), json!(chest_id));
            denied_params.insert("reason".into(), json!("missing_key"));
            denied_params.insert("required_key".into(), json!(required_key));
            *last_ref = instr.event(EventDraft {
                kind: EventKind::Action,
                name: "chest.open_denied".into(),
                params: denied_params,
                result: Some(json!({"opened": false})),
                parent: Some(interact_ref),
                interaction: Some(input_ref),
                source: Some(GAME_ID.into()),
            });
            return format!("The vault_chest is locked. Requires {required_key}.");
        }

        self.chests.get_mut("vault_chest").unwrap().opened = true;
        let opened_ref = instr.event(EventDraft {
            kind: EventKind::StateChange,
            name: "chest.opened".into(),
            params: {
                let mut m = Map::new();
                m.insert("chest_id".into(), json!(chest_id));
                m
            },
            result: Some(json!({"opened": true})),
            parent: Some(interact_ref),
            interaction: Some(input_ref),
            source: Some(GAME_ID.into()),
        });
        *last_ref = opened_ref;

        let base_gold = 20 + (self.next_u64() % 41) as i64; // 20..=60
        let mut gold_ctx = Map::new();
        gold_ctx.insert("chest_id".into(), json!(chest_id));
        gold_ctx.insert("item".into(), json!("gold"));
        gold_ctx.insert("base_quantity".into(), json!(base_gold));
        let gold_qty = instr
            .decide(
                Some(opened_ref),
                "chest.loot_quantity",
                gold_ctx,
                json!(base_gold),
            )
            .as_i64()
            .unwrap_or(base_gold)
            .max(0) as u64;

        let mut ruby_ctx = Map::new();
        ruby_ctx.insert("chest_id".into(), json!(chest_id));
        ruby_ctx.insert("item".into(), json!("ruby"));
        ruby_ctx.insert("base_quantity".into(), json!(1));
        let ruby_qty = instr
            .decide(Some(opened_ref), "chest.loot_quantity", ruby_ctx, json!(1))
            .as_i64()
            .unwrap_or(1)
            .max(0) as u64;

        *self.inventory.entry("gold".into()).or_insert(0) += gold_qty;
        *last_ref = instr.event(EventDraft {
            kind: EventKind::StateChange,
            name: "inventory.add".into(),
            params: {
                let mut m = Map::new();
                m.insert("item".into(), json!("gold"));
                m.insert("quantity".into(), json!(gold_qty));
                m
            },
            result: Some(json!({"new_quantity": self.inventory["gold"]})),
            parent: Some(opened_ref),
            interaction: Some(input_ref),
            source: Some(GAME_ID.into()),
        });

        *self.inventory.entry("ruby".into()).or_insert(0) += ruby_qty;
        *last_ref = instr.event(EventDraft {
            kind: EventKind::StateChange,
            name: "inventory.add".into(),
            params: {
                let mut m = Map::new();
                m.insert("item".into(), json!("ruby"));
                m.insert("quantity".into(), json!(ruby_qty));
                m
            },
            result: Some(json!({"new_quantity": self.inventory["ruby"]})),
            parent: Some(opened_ref),
            interaction: Some(input_ref),
            source: Some(GAME_ID.into()),
        });

        format!("Opened vault_chest! Received gold x{gold_qty}, ruby x{ruby_qty}.")
    }

    fn describe_room(&self) -> String {
        let items = self
            .room_items
            .get(&self.room)
            .map(|s| s.iter().cloned().collect::<Vec<_>>())
            .unwrap_or_default();
        let items_str = if items.is_empty() {
            "none".to_string()
        } else {
            items.join(", ")
        };
        let extra = if self.room == "vault" {
            let opened = self.chests["vault_chest"].opened;
            format!(
                " Chest: vault_chest ({}).",
                if opened { "opened" } else { "locked" }
            )
        } else {
            String::new()
        };
        format!(
            "Room: {}. Exits: {}. Items: {}.{}",
            self.room,
            self.exits_for(&self.room).join(", "),
            items_str,
            extra
        )
    }
}
