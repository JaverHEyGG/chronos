use chronos_patch::{
    HookRegistry, PatchEngine, export_patches_json, parse_patch_file, validate_patch,
};
use chronos_protocol::{
    ConditionOp, FieldSpec, HookSpec, PatchAction, PatchCondition, PatchRule, PatchTarget,
    ValueType,
};
use serde_json::{Map, Value, json};

fn registry() -> HookRegistry {
    let reg = HookRegistry::new();
    reg.register_for_game(
        "keyhold",
        vec![
            HookSpec {
                game_id: Some("keyhold".into()),
                name: "chest.can_open".into(),
                description: "Can open chest".into(),
                context: vec![
                    FieldSpec {
                        name: "chest_id".into(),
                        ty: ValueType::String,
                        description: "".into(),
                    },
                    FieldSpec {
                        name: "has_key".into(),
                        ty: ValueType::Bool,
                        description: "".into(),
                    },
                ],
                result: ValueType::Bool,
            },
            HookSpec {
                game_id: Some("keyhold".into()),
                name: "chest.loot_quantity".into(),
                description: "Loot amount".into(),
                context: vec![FieldSpec {
                    name: "item".into(),
                    ty: ValueType::String,
                    description: "".into(),
                }],
                result: ValueType::Int,
            },
        ],
    );
    reg
}

#[test]
fn validates_against_hook_spec() {
    let reg = registry();
    let valid = PatchRule {
        id: "p1".into(),
        name: "Open vault".into(),
        description: "".into(),
        enabled: true,
        priority: 0,
        target: PatchTarget {
            game: "keyhold".into(),
            hook: "chest.can_open".into(),
        },
        conditions: vec![PatchCondition {
            path: "chest_id".into(),
            op: ConditionOp::Eq,
            value: Some(json!("vault_chest")),
        }],
        action: PatchAction::Override { value: json!(true) },
    };
    assert!(validate_patch(&valid, &reg).is_empty());

    let mut invalid = valid.clone();
    invalid.action = PatchAction::Add { value: 5.0 };
    assert!(!validate_patch(&invalid, &reg).is_empty());

    let mut bad_field = valid;
    bad_field.conditions[0].path = "nonexistent".into();
    assert!(!validate_patch(&bad_field, &reg).is_empty());
}

#[test]
fn evaluates_priority_override_and_numeric_composition() {
    let add = PatchRule {
        id: "p-add".into(),
        name: "Add 10".into(),
        description: "".into(),
        enabled: true,
        priority: 10,
        target: PatchTarget {
            game: "keyhold".into(),
            hook: "chest.loot_quantity".into(),
        },
        conditions: vec![PatchCondition {
            path: "item".into(),
            op: ConditionOp::Eq,
            value: Some(json!("gold")),
        }],
        action: PatchAction::Add { value: 10.0 },
    };
    let mul = PatchRule {
        id: "p-mul".into(),
        name: "Double".into(),
        description: "".into(),
        enabled: true,
        priority: 5,
        target: PatchTarget {
            game: "keyhold".into(),
            hook: "chest.loot_quantity".into(),
        },
        conditions: vec![],
        action: PatchAction::Multiply { value: 2.0 },
    };

    let engine = PatchEngine::new(vec![mul, add]);
    let mut ctx = Map::new();
    ctx.insert("item".into(), json!("gold"));
    let dec = engine.evaluate("keyhold", "chest.loot_quantity", &ctx, json!(25));
    // Priority 10 (+10 -> 35) then priority 5 (*2 -> 70)
    assert_eq!(dec.value, json!(70));
    assert_eq!(dec.applied.len(), 2);

    // Override stops chain
    engine.upsert_rule(PatchRule {
        id: "p-ovr".into(),
        name: "Force 99".into(),
        description: "".into(),
        enabled: true,
        priority: 20,
        target: PatchTarget {
            game: "keyhold".into(),
            hook: "chest.loot_quantity".into(),
        },
        conditions: vec![],
        action: PatchAction::Override { value: json!(99) },
    });
    let dec2 = engine.evaluate("keyhold", "chest.loot_quantity", &ctx, json!(25));
    assert_eq!(dec2.value, json!(99));
    assert_eq!(dec2.applied.len(), 1);
}

#[test]
fn import_export_single_and_array() {
    let rule = PatchRule {
        id: "p1".into(),
        name: "Bypass".into(),
        description: "".into(),
        enabled: true,
        priority: 0,
        target: PatchTarget {
            game: "keyhold".into(),
            hook: "chest.can_open".into(),
        },
        conditions: vec![],
        action: PatchAction::Override {
            value: Value::Bool(true),
        },
    };
    let s = export_patches_json(std::slice::from_ref(&rule)).unwrap();
    let parsed = parse_patch_file(&s).unwrap();
    assert_eq!(parsed, vec![rule.clone()]);

    let arr = export_patches_json(&[rule.clone(), rule.clone()]).unwrap();
    let parsed_arr = parse_patch_file(&arr).unwrap();
    assert_eq!(parsed_arr.len(), 2);
}
