use jsir_core::*;

pub fn analyze_function_effects(module: &IrModule, func: &Function) -> EffectSet {
    let mut effects = EffectSet::new();

    // Traverse ALL blocks of the function
    for block in module.function_blocks(func) {
        for stmt_id in &block.stmts {
            if let Some(stmt) = module.get_stmt(*stmt_id) {
                analyze_statement_effects(module, stmt, &mut effects);
            }
        }
        // Analyze terminator expressions
        match &block.terminator {
            Terminator::Throw { value } => {
                effects.add(Effect::Throws);
                analyze_expr_effects_deep(module, *value, &mut effects);
            }
            Terminator::Return { value: Some(eid) } => {
                analyze_expr_effects_deep(module, *eid, &mut effects);
            }
            Terminator::Branch { condition, .. } => {
                analyze_expr_effects_deep(module, *condition, &mut effects);
            }
            _ => {}
        }
    }

    if effects.effects.is_empty() {
        effects.add(Effect::Pure);
    }

    effects
}

fn analyze_statement_effects(module: &IrModule, stmt: &Statement, effects: &mut EffectSet) {
    match stmt {
        Statement::Assign { target, value, .. } => {
            match target {
                Place::Global(name) => effects.add(Effect::WritesGlobal(name.clone())),
                Place::Property { object, property } => {
                    effects.add(Effect::WritesProperty(*object, property.clone()));
                }
                Place::Local(var) => effects.add(Effect::WritesLocal(*var)),
            }
            analyze_expr_effects_deep(module, *value, effects);
        }
        Statement::Expr(expr_id, _) => {
            analyze_expr_effects_deep(module, *expr_id, effects);
        }
        Statement::VarDecl { init, .. } => {
            if let Some(expr_id) = init {
                analyze_expr_effects_deep(module, *expr_id, effects);
            }
        }
    }
}

fn analyze_expr_effects_deep(module: &IrModule, expr_id: ExprId, effects: &mut EffectSet) {
    let Some(expr) = module.get_expr(expr_id) else {
        return;
    };

    match expr {
        Expr::Call { callee, args } => {
            match callee.as_ref() {
                Expr::PropertyAccess { object, property } => {
                    // e.g., jwt.verify, res.status, console.log
                    let obj_name = resolve_expr_name(module, *object);
                    effects.add(Effect::CallsUnknown);
                    if !obj_name.starts_with("var_") && obj_name != "<unknown>" {
                        let full_name = format!("{obj_name}.{property}");
                        effects.add(Effect::ReadsGlobal(full_name));
                    }
                }
                Expr::GlobalRef(name) => {
                    effects.add(Effect::ReadsGlobal(name.clone()));
                    effects.add(Effect::CallsUnknown);
                }
                Expr::VarRef(_) => {
                    effects.add(Effect::CallsUnknown);
                }
                _ => effects.add(Effect::CallsUnknown),
            }
            for arg in args {
                analyze_expr_effects_deep(module, *arg, effects);
            }
        }
        Expr::GlobalRef(name) => {
            effects.add(Effect::ReadsGlobal(name.clone()));
        }
        Expr::PropertyAccess { object, property } => {
            effects.add(Effect::ReadsProperty(*object, property.clone()));
            analyze_expr_effects_deep(module, *object, effects);
        }
        Expr::Assign { target, value } => {
            match target.as_ref() {
                Place::Global(name) => effects.add(Effect::WritesGlobal(name.clone())),
                Place::Property { object, property } => {
                    effects.add(Effect::WritesProperty(*object, property.clone()));
                }
                Place::Local(var) => effects.add(Effect::WritesLocal(*var)),
            }
            analyze_expr_effects_deep(module, *value, effects);
        }
        Expr::Await(inner) => {
            effects.add(Effect::Awaits);
            analyze_expr_effects_deep(module, *inner, effects);
        }
        Expr::Yield(inner) => {
            effects.add(Effect::Yields);
            analyze_expr_effects_deep(module, *inner, effects);
        }
        Expr::New { callee, args } => {
            effects.add(Effect::CallsUnknown);
            analyze_expr_effects_deep(module, *callee, effects);
            for arg in args {
                analyze_expr_effects_deep(module, *arg, effects);
            }
        }
        Expr::BinaryOp { left, right, .. } => {
            analyze_expr_effects_deep(module, *left, effects);
            analyze_expr_effects_deep(module, *right, effects);
        }
        Expr::UnaryOp { operand, op } => {
            if matches!(op, UnOp::Delete) {
                effects.add(Effect::CallsUnknown);
            }
            analyze_expr_effects_deep(module, *operand, effects);
        }
        Expr::Ternary {
            condition,
            consequent,
            alternate,
        } => {
            analyze_expr_effects_deep(module, *condition, effects);
            analyze_expr_effects_deep(module, *consequent, effects);
            analyze_expr_effects_deep(module, *alternate, effects);
        }
        Expr::Array(elements) => {
            for el in elements {
                analyze_expr_effects_deep(module, *el, effects);
            }
        }
        Expr::Object(props) => {
            for (_, v) in props {
                analyze_expr_effects_deep(module, *v, effects);
            }
        }
        Expr::TemplateLiteral { exprs, .. } => {
            for e in exprs {
                analyze_expr_effects_deep(module, *e, effects);
            }
        }
        Expr::VarRef(_) | Expr::Literal(_) | Expr::Function(_) => {}
    }
}

fn resolve_expr_name(module: &IrModule, expr_id: ExprId) -> String {
    match module.get_expr(expr_id) {
        Some(Expr::GlobalRef(name)) => name.clone(),
        Some(Expr::VarRef(var_id)) => format!("var_{}", var_id.0),
        Some(Expr::PropertyAccess { object, property }) => {
            let obj = resolve_expr_name(module, *object);
            format!("{obj}.{property}")
        }
        _ => "<unknown>".to_string(),
    }
}

pub fn classify_purity(effects: &EffectSet) -> &'static str {
    if effects.is_pure() {
        "pure"
    } else {
        "impure"
    }
}

pub fn format_effects(effects: &EffectSet) -> Vec<String> {
    let mut result = Vec::new();
    let mut seen = std::collections::HashSet::new();

    for effect in &effects.effects {
        let s = match effect {
            Effect::Pure => "pure".to_string(),
            Effect::ReadsGlobal(n) => format!("reads_global:{n}"),
            Effect::WritesGlobal(n) => format!("writes_global:{n}"),
            Effect::ReadsProperty(_, p) => format!("reads_property:{p}"),
            Effect::WritesProperty(_, p) => format!("writes_property:{p}"),
            Effect::CallsUnknown => "calls_unknown".to_string(),
            Effect::Throws => "throws".to_string(),
            Effect::Awaits => "awaits".to_string(),
            Effect::Yields => "yields".to_string(),
            Effect::ReadsLocal(_)
            | Effect::WritesLocal(_)
            | Effect::ReadsClosure(_)
            | Effect::WritesClosure(_) => continue,
        };
        if seen.insert(s.clone()) {
            result.push(s);
        }
    }
    result
}
