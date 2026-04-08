use jsir_core::*;

pub fn cyclomatic_complexity(module: &IrModule, func: &Function) -> u32 {
    let mut complexity: u32 = 1; // Base complexity

    // Count decision points in all blocks of the function
    for block in module.function_blocks(func) {
        // Branches add to complexity
        match &block.terminator {
            Terminator::Branch { else_block, .. } => {
                complexity += 1;
                if else_block.is_some() {
                    // else_if chains: each condition is a decision point
                    // already counted by the branch itself
                }
            }
            _ => {}
        }

        // Count complexity in statements
        for stmt_id in &block.stmts {
            if let Some(stmt) = module.get_stmt(*stmt_id) {
                complexity += count_stmt_complexity(module, stmt);
            }
        }

        // Count complexity in terminator expressions
        match &block.terminator {
            Terminator::Branch { condition, .. } => {
                complexity += count_expr_complexity(module, *condition);
            }
            Terminator::Return { value: Some(eid) } => {
                complexity += count_expr_complexity(module, *eid);
            }
            _ => {}
        }
    }

    complexity
}

fn count_stmt_complexity(module: &IrModule, stmt: &Statement) -> u32 {
    match stmt {
        Statement::Expr(expr_id, _) | Statement::Assign { value: expr_id, .. } => {
            count_expr_complexity(module, *expr_id)
        }
        Statement::VarDecl { init, .. } => {
            init.map(|eid| count_expr_complexity(module, eid)).unwrap_or(0)
        }
    }
}

fn count_expr_complexity(module: &IrModule, expr_id: ExprId) -> u32 {
    let Some(expr) = module.get_expr(expr_id) else {
        return 0;
    };

    match expr {
        Expr::BinaryOp { op, left, right } => {
            let op_complexity = match op {
                BinOp::And | BinOp::Or | BinOp::Coalesce => 1,
                _ => 0,
            };
            op_complexity
                + count_expr_complexity(module, *left)
                + count_expr_complexity(module, *right)
        }
        Expr::Ternary { condition, consequent, alternate } => {
            1 + count_expr_complexity(module, *condition)
                + count_expr_complexity(module, *consequent)
                + count_expr_complexity(module, *alternate)
        }
        Expr::Call { args, .. } => {
            args.iter().map(|a| count_expr_complexity(module, *a)).sum()
        }
        Expr::New { args, .. } => {
            args.iter().map(|a| count_expr_complexity(module, *a)).sum()
        }
        _ => 0,
    }
}
