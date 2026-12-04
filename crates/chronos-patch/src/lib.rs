use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use chronos_protocol::{
    ConditionOp, Decision, HookSpec, PatchAction, PatchApplication, PatchCondition, PatchRule,
    ValueType,
};
use serde_json::{Map, Value};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum PatchError {
    #[error("invalid patch: {0}")]
    Validation(String),
    #[error("serialization error: {0}")]
    Json(#[from] serde_json::Error),
}

pub type Result<T> = std::result::Result<T, PatchError>;

#[derive(Debug, Clone, Default)]
pub struct HookRegistry {
    hooks: Arc<RwLock<HashMap<(String, String), HookSpec>>>,
}

impl HookRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register_for_game(&self, game_id: &str, specs: impl IntoIterator<Item = HookSpec>) {
        let mut guard = self.hooks.write().expect("hook registry lock");
        for mut spec in specs {
            if spec.game_id.is_none() {
                spec.game_id = Some(game_id.to_string());
            }
            guard.insert((game_id.to_string(), spec.name.clone()), spec);
        }
    }

    pub fn get(&self, game_id: &str, hook: &str) -> Option<HookSpec> {
        let guard = self.hooks.read().expect("hook registry lock");
        guard.get(&(game_id.to_string(), hook.to_string())).cloned()
    }

    pub fn list(&self) -> Vec<HookSpec> {
        let guard = self.hooks.read().expect("hook registry lock");
        let mut out: Vec<HookSpec> = guard.values().cloned().collect();
        out.sort_by(|a, b| a.game_id.cmp(&b.game_id).then_with(|| a.name.cmp(&b.name)));
        out
    }
}

#[derive(Debug, Clone, Default)]
pub struct PatchEngine {
    rules: Arc<RwLock<Vec<PatchRule>>>,
}

impl PatchEngine {
    pub fn new(initial_rules: Vec<PatchRule>) -> Self {
        Self {
            rules: Arc::new(RwLock::new(initial_rules)),
        }
    }

    pub fn set_rules(&self, rules: Vec<PatchRule>) {
        let mut guard = self.rules.write().expect("patch lock");
        *guard = rules;
    }

    pub fn list_rules(&self) -> Vec<PatchRule> {
        self.rules.read().expect("patch lock").clone()
    }

    pub fn upsert_rule(&self, rule: PatchRule) {
        let mut guard = self.rules.write().expect("patch lock");
        if let Some(existing) = guard.iter_mut().find(|r| r.id == rule.id) {
            *existing = rule;
        } else {
            guard.push(rule);
        }
    }

    pub fn remove_rule(&self, id: &str) -> bool {
        let mut guard = self.rules.write().expect("patch lock");
        let before = guard.len();
        guard.retain(|r| r.id != id);
        guard.len() != before
    }

    pub fn set_enabled(&self, id: &str, enabled: bool) -> bool {
        let mut guard = self.rules.write().expect("patch lock");
        if let Some(rule) = guard.iter_mut().find(|r| r.id == id) {
            rule.enabled = enabled;
            true
        } else {
            false
        }
    }

    pub fn evaluate(
        &self,
        game_id: &str,
        hook: &str,
        context: &Map<String, Value>,
        default: Value,
    ) -> Decision {
        let rules = self.rules.read().expect("patch lock");
        let mut matching: Vec<&PatchRule> = rules
            .iter()
            .filter(|r| {
                r.enabled
                    && r.target.game == game_id
                    && r.target.hook == hook
                    && r.conditions
                        .iter()
                        .all(|cond| eval_condition(cond, context))
            })
            .collect();

        // Sort descending by priority; tie-break stably by id.
        matching.sort_by(|a, b| b.priority.cmp(&a.priority).then_with(|| a.id.cmp(&b.id)));

        let mut current = default;
        let mut applied = Vec::new();

        for rule in matching {
            let before = current.clone();
            match &rule.action {
                PatchAction::Override { value } => {
                    current = value.clone();
                    applied.push(PatchApplication {
                        patch_id: rule.id.clone(),
                        patch_name: rule.name.clone(),
                        before,
                        after: current.clone(),
                    });
                    break;
                }
                PatchAction::Add { value } => {
                    if let Some(next) = apply_numeric(&current, *value, NumericOp::Add) {
                        current = next;
                        applied.push(PatchApplication {
                            patch_id: rule.id.clone(),
                            patch_name: rule.name.clone(),
                            before,
                            after: current.clone(),
                        });
                    }
                }
                PatchAction::Multiply { value } => {
                    if let Some(next) = apply_numeric(&current, *value, NumericOp::Multiply) {
                        current = next;
                        applied.push(PatchApplication {
                            patch_id: rule.id.clone(),
                            patch_name: rule.name.clone(),
                            before,
                            after: current.clone(),
                        });
                    }
                }
            }
        }

        Decision {
            value: current,
            applied,
        }
    }
}

enum NumericOp {
    Add,
    Multiply,
}

fn apply_numeric(val: &Value, operand: f64, op: NumericOp) -> Option<Value> {
    if let Some(i) = val.as_i64() {
        let res = match op {
            NumericOp::Add => (i as f64) + operand,
            NumericOp::Multiply => (i as f64) * operand,
        };
        if res.fract() == 0.0 && res >= i64::MIN as f64 && res <= i64::MAX as f64 {
            return Some(Value::from(res.round() as i64));
        }
        return serde_json::Number::from_f64(res).map(Value::Number);
    }
    if let Some(f) = val.as_f64() {
        let res = match op {
            NumericOp::Add => f + operand,
            NumericOp::Multiply => f * operand,
        };
        return serde_json::Number::from_f64(res).map(Value::Number);
    }
    None
}

pub fn lookup_path<'a>(context: &'a Map<String, Value>, path: &str) -> Option<&'a Value> {
    let mut parts = path.split('.');
    let first = parts.next()?;
    let mut cur = context.get(first)?;
    for part in parts {
        cur = cur.get(part)?;
    }
    Some(cur)
}

fn eval_condition(cond: &PatchCondition, context: &Map<String, Value>) -> bool {
    let actual = lookup_path(context, &cond.path);
    match cond.op {
        ConditionOp::Exists => actual.is_some(),
        ConditionOp::NotExists => actual.is_none(),
        ConditionOp::Eq => match (actual, cond.value.as_ref()) {
            (Some(a), Some(b)) => values_equal(a, b),
            _ => false,
        },
        ConditionOp::Ne => match (actual, cond.value.as_ref()) {
            (Some(a), Some(b)) => !values_equal(a, b),
            (None, Some(_)) => true,
            _ => false,
        },
        ConditionOp::Gt => compare_num(actual, cond.value.as_ref(), |a, b| a > b),
        ConditionOp::Gte => compare_num(actual, cond.value.as_ref(), |a, b| a >= b),
        ConditionOp::Lt => compare_num(actual, cond.value.as_ref(), |a, b| a < b),
        ConditionOp::Lte => compare_num(actual, cond.value.as_ref(), |a, b| a <= b),
        ConditionOp::Contains => match (actual, cond.value.as_ref()) {
            (Some(Value::String(s)), Some(Value::String(sub))) => s.contains(sub.as_str()),
            (Some(Value::Array(arr)), Some(v)) => arr.iter().any(|item| values_equal(item, v)),
            _ => false,
        },
    }
}

fn values_equal(a: &Value, b: &Value) -> bool {
    if a == b {
        return true;
    }
    if let (Some(fa), Some(fb)) = (a.as_f64(), b.as_f64()) {
        return (fa - fb).abs() < f64::EPSILON;
    }
    false
}

fn compare_num(
    actual: Option<&Value>,
    expected: Option<&Value>,
    cmp: fn(f64, f64) -> bool,
) -> bool {
    match (
        actual.and_then(|v| v.as_f64()),
        expected.and_then(|v| v.as_f64()),
    ) {
        (Some(a), Some(b)) => cmp(a, b),
        _ => false,
    }
}

pub fn validate_patch(rule: &PatchRule, registry: &HookRegistry) -> Vec<String> {
    let mut errors = Vec::new();
    if rule.id.trim().is_empty() {
        errors.push("patch id cannot be empty".into());
    }
    if rule.name.trim().is_empty() {
        errors.push("patch name cannot be empty".into());
    }
    if rule.target.game.trim().is_empty() {
        errors.push("target game cannot be empty".into());
    }
    if rule.target.hook.trim().is_empty() {
        errors.push("target hook cannot be empty".into());
    }

    let Some(spec) = registry.get(&rule.target.game, &rule.target.hook) else {
        errors.push(format!(
            "unknown hook '{}' for game '{}'",
            rule.target.hook, rule.target.game
        ));
        return errors;
    };

    // Validate condition paths against context field specs.
    for cond in &rule.conditions {
        let root_field = cond.path.split('.').next().unwrap_or("");
        let field = spec.context.iter().find(|f| f.name == root_field);
        if field.is_none() {
            errors.push(format!(
                "condition path '{}' is not present in hook '{}' context",
                cond.path, spec.name
            ));
        }
        if !matches!(cond.op, ConditionOp::Exists | ConditionOp::NotExists) && cond.value.is_none()
        {
            errors.push(format!(
                "condition on '{}' requires a comparison value",
                cond.path
            ));
        }
    }

    // Validate action matches hook result type.
    match (&rule.action, spec.result) {
        (PatchAction::Override { value }, ValueType::Bool) if !value.is_boolean() => {
            errors.push("override action value must be a boolean for this hook".into());
        }
        (PatchAction::Override { value }, ValueType::Int) if value.as_i64().is_none() => {
            errors.push("override action value must be an integer for this hook".into());
        }
        (PatchAction::Override { value }, ValueType::Float) if value.as_f64().is_none() => {
            errors.push("override action value must be a number for this hook".into());
        }
        (PatchAction::Override { value }, ValueType::String) if !value.is_string() => {
            errors.push("override action value must be a string for this hook".into());
        }
        (
            PatchAction::Add { .. } | PatchAction::Multiply { .. },
            ValueType::Bool | ValueType::String,
        ) => {
            errors.push("add/multiply actions require a numeric hook result type".into());
        }
        _ => {}
    }

    errors
}

pub fn parse_patch_file(json_str: &str) -> Result<Vec<PatchRule>> {
    let val: Value = serde_json::from_str(json_str)?;
    if val.is_array() {
        let rules: Vec<PatchRule> = serde_json::from_value(val)?;
        Ok(rules)
    } else {
        let rule: PatchRule = serde_json::from_value(val)?;
        Ok(vec![rule])
    }
}

pub fn export_patches_json(rules: &[PatchRule]) -> Result<String> {
    if rules.len() == 1 {
        Ok(serde_json::to_string_pretty(&rules[0])?)
    } else {
        Ok(serde_json::to_string_pretty(rules)?)
    }
}
