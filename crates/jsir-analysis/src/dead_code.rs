use jsir_core::*;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeadCodeWarning {
    pub lines: Vec<u32>,
    pub reason: String,
}

pub fn detect_dead_code(module: &IrModule) -> Vec<DeadCodeWarning> {
    let mut warnings = Vec::new();

    for block in &module.blocks {
        match &block.terminator {
            Terminator::Return { .. } | Terminator::Throw { .. } => {
                // Check if there are statements after this block that are unreachable
                let reason = match &block.terminator {
                    Terminator::Return { .. } => "unreachable_after_return",
                    Terminator::Throw { .. } => "unreachable_after_throw",
                    _ => unreachable!(),
                };

                // Find blocks that follow this one and aren't reachable via other paths
                for other_block in &module.blocks {
                    if other_block.id.0 == block.id.0 + 1
                        && !is_reachable_from_other_block(module, other_block.id, block.id)
                    {
                        if !other_block.stmts.is_empty() {
                            warnings.push(DeadCodeWarning {
                                lines: vec![other_block.id.0],
                                reason: reason.to_string(),
                            });
                        }
                    }
                }
            }
            _ => {}
        }
    }

    warnings
}

fn is_reachable_from_other_block(module: &IrModule, target: BlockId, exclude: BlockId) -> bool {
    for block in &module.blocks {
        if block.id == exclude {
            continue;
        }
        match &block.terminator {
            Terminator::Jump(dest) if *dest == target => return true,
            Terminator::Branch {
                then_block,
                else_block,
                ..
            } => {
                if *then_block == target {
                    return true;
                }
                if else_block.as_ref() == Some(&target) {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}
