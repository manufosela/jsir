use jsir_core::*;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeadCodeWarning {
    pub lines: Vec<u32>,
    pub reason: String,
}

pub fn detect_dead_code(module: &IrModule) -> Vec<DeadCodeWarning> {
    let mut warnings = Vec::new();

    for func in &module.functions {
        detect_dead_code_in_function(module, func, &mut warnings);
    }

    warnings
}

fn detect_dead_code_in_function(
    module: &IrModule,
    func: &Function,
    warnings: &mut Vec<DeadCodeWarning>,
) {
    let blocks = module.function_blocks(func);

    for block in &blocks {
        // Check if there are statements after a return/throw terminator in the same block
        // This happens when the body block has stmts followed by a return terminator,
        // and the subsequent sibling statements are unreachable
        match &block.terminator {
            Terminator::Return { .. } | Terminator::Throw { .. } => {
                // Find the next block by ID that belongs to this function
                // and check if it's reachable from other paths
                let next_block_id = BlockId(block.id.0 + 1);
                if let Some(next_block) = module.get_block(next_block_id) {
                    // Check if next_block is part of this function's blocks
                    let is_in_function = blocks.iter().any(|b| b.id == next_block_id);
                    if !is_in_function && next_block.start_line > 0 && !next_block.stmts.is_empty()
                    {
                        let reason = match &block.terminator {
                            Terminator::Return { .. } => "unreachable_after_return",
                            Terminator::Throw { .. } => "unreachable_after_throw",
                            _ => unreachable!(),
                        };

                        let lines: Vec<u32> = next_block
                            .stmts
                            .iter()
                            .filter_map(|sid| {
                                module.get_stmt(*sid).map(|s| match s {
                                    Statement::Assign { line, .. } => *line,
                                    Statement::Expr(_, line) => *line,
                                    Statement::VarDecl { line, .. } => *line,
                                })
                            })
                            .collect();

                        if !lines.is_empty() {
                            warnings.push(DeadCodeWarning {
                                lines,
                                reason: reason.to_string(),
                            });
                        }
                    }
                }
            }
            _ => {}
        }
    }

    // Also detect within a block: statements after return/throw within the body block
    if let Some(body) = module.get_block(func.body) {
        let found_terminator = false;
        let mut dead_lines = Vec::new();
        let mut reason = String::new();

        for stmt_id in &body.stmts {
            if found_terminator {
                if let Some(stmt) = module.get_stmt(*stmt_id) {
                    let line = match stmt {
                        Statement::Assign { line, .. } => *line,
                        Statement::Expr(_, line) => *line,
                        Statement::VarDecl { line, .. } => *line,
                    };
                    if line > 0 {
                        dead_lines.push(line);
                    }
                }
            }

            // Check if this statement's expression contains a return block
            // The terminator-based approach handles this via blocks
        }

        // Check stmts in the body block that come after a return/throw block was flushed
        // This is detected by looking at blocks that are children of the function
        let all_blocks = module.function_blocks(func);
        for block in all_blocks.iter() {
            match &block.terminator {
                Terminator::Return { .. } => {
                    reason = "unreachable_after_return".to_string();
                }
                Terminator::Throw { .. } => {
                    reason = "unreachable_after_throw".to_string();
                }
                _ => continue,
            }

            // Check if body block has stmts that come after this terminator block
            if block.id != func.body {
                // Stmts in the body block after this return/throw are dead
                if let Some(body_block) = module.get_block(func.body) {
                    // Find stmts in body that have line > block's last stmt line
                    let block_line = block.start_line;
                    for sid in &body_block.stmts {
                        if let Some(stmt) = module.get_stmt(*sid) {
                            let line = match stmt {
                                Statement::Assign { line, .. } => *line,
                                Statement::Expr(_, line) => *line,
                                Statement::VarDecl { line, .. } => *line,
                            };
                            if line > block_line && !dead_lines.contains(&line) {
                                dead_lines.push(line);
                            }
                        }
                    }
                }
            }
        }

        if !dead_lines.is_empty() && !reason.is_empty() {
            dead_lines.sort();
            dead_lines.dedup();
            warnings.push(DeadCodeWarning {
                lines: dead_lines,
                reason,
            });
        }
    }
}
