use jsir_core::*;

pub fn cyclomatic_complexity(module: &IrModule, func: &Function) -> u32 {
    let mut complexity: u32 = 1;

    if let Some(block) = module.get_block(func.body) {
        complexity += count_block_complexity(module, block);
    }

    complexity
}

fn count_block_complexity(module: &IrModule, block: &Block) -> u32 {
    let mut complexity: u32 = 0;

    match &block.terminator {
        Terminator::Branch { else_block, .. } => {
            complexity += 1;
            if else_block.is_some() {
                // else branch doesn't add to cyclomatic complexity by itself,
                // but the condition does (already counted above)
            }
        }
        _ => {}
    }

    for stmt_id in &block.stmts {
        if let Some(stmt) = module.get_stmt(*stmt_id) {
            complexity += count_statement_complexity(module, stmt);
        }
    }

    complexity
}

fn count_statement_complexity(module: &IrModule, stmt: &Statement) -> u32 {
    let mut complexity = 0;

    match stmt {
        Statement::Expr(expr_id) | Statement::Assign { value: expr_id, .. } => {
            complexity += count_expr_complexity(module, *expr_id);
        }
        Statement::VarDecl { init, .. } => {
            if let Some(expr_id) = init {
                complexity += count_expr_complexity(module, *expr_id);
            }
        }
    }

    complexity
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
        Expr::Ternary {
            condition,
            consequent,
            alternate,
        } => {
            1 + count_expr_complexity(module, *condition)
                + count_expr_complexity(module, *consequent)
                + count_expr_complexity(module, *alternate)
        }
        Expr::Call { args, .. } => {
            args.iter()
                .map(|a| count_expr_complexity(module, *a))
                .sum()
        }
        _ => 0,
    }
}
