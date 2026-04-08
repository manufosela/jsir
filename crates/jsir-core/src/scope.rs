use serde::{Deserialize, Serialize};

use crate::node::VarId;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Capture {
    pub var: VarId,
    pub kind: CaptureKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CaptureKind {
    ByRef,
    ByValue,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScopeChain {
    pub scopes: Vec<Scope>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Scope {
    pub id: u32,
    pub parent: Option<u32>,
    pub bindings: Vec<Binding>,
    pub kind: ScopeKind,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ScopeKind {
    Global,
    Function,
    Block,
    Catch,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Binding {
    pub var: VarId,
    pub name: String,
    pub kind: BindingKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BindingKind {
    Var,
    Let,
    Const,
    Param,
    Function,
    CatchParam,
}

impl ScopeChain {
    pub fn new() -> Self {
        Self {
            scopes: vec![Scope {
                id: 0,
                parent: None,
                bindings: Vec::new(),
                kind: ScopeKind::Global,
            }],
        }
    }

    pub fn push_scope(&mut self, kind: ScopeKind) -> u32 {
        let id = self.scopes.len() as u32;
        let parent = Some(id.saturating_sub(1));
        self.scopes.push(Scope {
            id,
            parent,
            bindings: Vec::new(),
            kind,
        });
        id
    }

    pub fn add_binding(&mut self, scope_id: u32, binding: Binding) {
        if let Some(scope) = self.scopes.iter_mut().find(|s| s.id == scope_id) {
            scope.bindings.push(binding);
        }
    }

    pub fn resolve(&self, scope_id: u32, name: &str) -> Option<VarId> {
        let scope = self.scopes.iter().find(|s| s.id == scope_id)?;
        if let Some(binding) = scope.bindings.iter().find(|b| b.name == name) {
            return Some(binding.var);
        }
        if let Some(parent) = scope.parent {
            self.resolve(parent, name)
        } else {
            None
        }
    }
}

impl Default for ScopeChain {
    fn default() -> Self {
        Self::new()
    }
}
