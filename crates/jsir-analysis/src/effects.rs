use jsir_core::*;

pub fn analyze_function_effects(module: &IrModule, func: &Function) -> EffectSet {
    let mut effects = EffectSet::new();

    if let Some(block) = module.get_block(func.body) {
        analyze_block_effects(module, block, &mut effects);
    }

    if effects.is_pure() && effects.effects.is_empty() {
        effects.add(Effect::Pure);
    }

    effects
}

fn analyze_block_effects(module: &IrModule, block: &Block, effects: &mut EffectSet) {
    for stmt_id in &block.stmts {
        if let Some(stmt) = module.get_stmt(*stmt_id) {
            analyze_statement_effects(module, stmt, effects);
        }
    }

    match &block.terminator {
        Terminator::Throw { .. } => effects.add(Effect::Throws),
        Terminator::Return { value } => {
            if let Some(expr_id) = value {
                analyze_expr_effects(module, *expr_id, effects);
            }
        }
        _ => {}
    }
}

fn analyze_statement_effects(module: &IrModule, stmt: &Statement, effects: &mut EffectSet) {
    match stmt {
        Statement::Assign { target, value } => {
            match target {
                Place::Global(name) => effects.add(Effect::WritesGlobal(name.clone())),
                Place::Property { object, property } => {
                    effects.add(Effect::WritesProperty(*object, property.clone()));
                }
                Place::Local(var) => effects.add(Effect::WritesLocal(*var)),
            }
            analyze_expr_effects(module, *value, effects);
        }
        Statement::Expr(expr_id) => {
            analyze_expr_effects(module, *expr_id, effects);
        }
        Statement::VarDecl { init, .. } => {
            if let Some(expr_id) = init {
                analyze_expr_effects(module, *expr_id, effects);
            }
        }
    }
}

fn analyze_expr_effects(module: &IrModule, expr_id: ExprId, effects: &mut EffectSet) {
    let Some(expr) = module.get_expr(expr_id) else {
        return;
    };

    match expr {
        Expr::Call { callee, args } => {
            match callee.as_ref() {
                Expr::GlobalRef(name) => {
                    effects.add(Effect::ReadsGlobal(name.clone()));
                    effects.add(Effect::CallsUnknown);
                }
                Expr::PropertyAccess { property, .. } => {
                    effects.add(Effect::CallsUnknown);
                    let _ = property; // property name tracked in CallsUnknown context
                }
                _ => effects.add(Effect::CallsUnknown),
            }
            for arg in args {
                analyze_expr_effects(module, *arg, effects);
            }
        }
        Expr::GlobalRef(name) => {
            effects.add(Effect::ReadsGlobal(name.clone()));
        }
        Expr::PropertyAccess { object, property } => {
            effects.add(Effect::ReadsProperty(*object, property.clone()));
            analyze_expr_effects(module, *object, effects);
        }
        Expr::Assign { target, value } => {
            match target.as_ref() {
                Place::Global(name) => effects.add(Effect::WritesGlobal(name.clone())),
                Place::Property { object, property } => {
                    effects.add(Effect::WritesProperty(*object, property.clone()));
                }
                Place::Local(var) => effects.add(Effect::WritesLocal(*var)),
            }
            analyze_expr_effects(module, *value, effects);
        }
        Expr::Await(_) => effects.add(Effect::Awaits),
        Expr::Yield(_) => effects.add(Effect::Yields),
        Expr::New { args, .. } => {
            effects.add(Effect::CallsUnknown);
            for arg in args {
                analyze_expr_effects(module, *arg, effects);
            }
        }
        Expr::BinaryOp { left, right, .. } => {
            analyze_expr_effects(module, *left, effects);
            analyze_expr_effects(module, *right, effects);
        }
        Expr::UnaryOp { operand, .. } => {
            analyze_expr_effects(module, *operand, effects);
        }
        Expr::Ternary {
            condition,
            consequent,
            alternate,
        } => {
            analyze_expr_effects(module, *condition, effects);
            analyze_expr_effects(module, *consequent, effects);
            analyze_expr_effects(module, *alternate, effects);
        }
        _ => {}
    }
}

pub fn classify_purity(effects: &EffectSet) -> &'static str {
    if effects.is_pure() {
        "pure"
    } else {
        "impure"
    }
}
