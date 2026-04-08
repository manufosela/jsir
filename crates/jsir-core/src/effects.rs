use serde::{Deserialize, Serialize};

use crate::node::{ExprId, VarId};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Effect {
    Pure,
    ReadsLocal(VarId),
    WritesLocal(VarId),
    ReadsClosure(VarId),
    WritesClosure(VarId),
    ReadsGlobal(String),
    WritesGlobal(String),
    ReadsProperty(ExprId, String),
    WritesProperty(ExprId, String),
    Throws,
    Awaits,
    Yields,
    CallsUnknown,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct EffectSet {
    pub effects: Vec<Effect>,
}

impl EffectSet {
    pub fn new() -> Self {
        Self {
            effects: Vec::new(),
        }
    }

    pub fn pure() -> Self {
        Self {
            effects: vec![Effect::Pure],
        }
    }

    pub fn add(&mut self, effect: Effect) {
        if !self.effects.contains(&effect) {
            self.effects.push(effect);
        }
    }

    pub fn merge(&mut self, other: &EffectSet) {
        for effect in &other.effects {
            self.add(effect.clone());
        }
    }

    pub fn is_pure(&self) -> bool {
        self.effects.is_empty() || self.effects.iter().all(|e| matches!(e, Effect::Pure))
    }

    pub fn has_side_effects(&self) -> bool {
        !self.is_pure()
    }

    pub fn reads_global(&self, name: &str) -> bool {
        self.effects
            .iter()
            .any(|e| matches!(e, Effect::ReadsGlobal(n) if n == name))
    }

    pub fn writes_global(&self, name: &str) -> bool {
        self.effects
            .iter()
            .any(|e| matches!(e, Effect::WritesGlobal(n) if n == name))
    }

    pub fn to_strings(&self) -> Vec<String> {
        self.effects
            .iter()
            .map(|e| match e {
                Effect::Pure => "pure".to_string(),
                Effect::ReadsLocal(v) => format!("reads_local:{}", v.0),
                Effect::WritesLocal(v) => format!("writes_local:{}", v.0),
                Effect::ReadsClosure(v) => format!("reads_closure:{}", v.0),
                Effect::WritesClosure(v) => format!("writes_closure:{}", v.0),
                Effect::ReadsGlobal(n) => format!("reads_global:{n}"),
                Effect::WritesGlobal(n) => format!("writes_global:{n}"),
                Effect::ReadsProperty(_, p) => format!("reads_property:{p}"),
                Effect::WritesProperty(_, p) => format!("writes_property:{p}"),
                Effect::Throws => "throws".to_string(),
                Effect::Awaits => "awaits".to_string(),
                Effect::Yields => "yields".to_string(),
                Effect::CallsUnknown => "calls_unknown".to_string(),
            })
            .collect()
    }
}
