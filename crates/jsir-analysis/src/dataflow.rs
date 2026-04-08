use jsir_core::*;

#[derive(Debug, Clone)]
pub struct UseDefChain {
    pub var: VarId,
    pub definitions: Vec<StmtId>,
    pub uses: Vec<ExprId>,
}

pub fn build_use_def_chains(module: &IrModule) -> Vec<UseDefChain> {
    let mut chains: Vec<UseDefChain> = Vec::new();

    for (idx, stmt) in module.statements.iter().enumerate() {
        let var = match stmt {
            Statement::VarDecl { var, .. } => Some(*var),
            Statement::Assign {
                target: Place::Local(var),
                ..
            } => Some(*var),
            _ => None,
        };
        if let Some(var) = var {
            if let Some(chain) = chains.iter_mut().find(|c| c.var == var) {
                chain.definitions.push(StmtId(idx as u32));
            } else {
                chains.push(UseDefChain {
                    var,
                    definitions: vec![StmtId(idx as u32)],
                    uses: Vec::new(),
                });
            }
        }
    }

    for (idx, expr) in module.expressions.iter().enumerate() {
        if let Expr::VarRef(var) = expr {
            if let Some(chain) = chains.iter_mut().find(|c| c.var == *var) {
                chain.uses.push(ExprId(idx as u32));
            }
        }
    }

    chains
}
