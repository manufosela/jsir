use serde::{Deserialize, Serialize};

use crate::node::{BlockId, FuncId};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ControlFlowGraph {
    pub entry: BlockId,
    pub edges: Vec<CfgEdge>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CfgEdge {
    pub from: BlockId,
    pub to: BlockId,
    pub kind: EdgeKind,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum EdgeKind {
    Unconditional,
    ConditionalTrue,
    ConditionalFalse,
    LoopBack,
    ExceptionHandler,
    FinallyEntry,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FunctionCfg {
    pub function: FuncId,
    pub cfg: ControlFlowGraph,
}

impl ControlFlowGraph {
    pub fn new(entry: BlockId) -> Self {
        Self {
            entry,
            edges: Vec::new(),
        }
    }

    pub fn add_edge(&mut self, from: BlockId, to: BlockId, kind: EdgeKind) {
        self.edges.push(CfgEdge { from, to, kind });
    }

    pub fn successors(&self, block: BlockId) -> Vec<BlockId> {
        self.edges
            .iter()
            .filter(|e| e.from == block)
            .map(|e| e.to)
            .collect()
    }

    pub fn predecessors(&self, block: BlockId) -> Vec<BlockId> {
        self.edges
            .iter()
            .filter(|e| e.to == block)
            .map(|e| e.from)
            .collect()
    }

    pub fn reachable_blocks(&self) -> Vec<BlockId> {
        let mut visited = Vec::new();
        let mut stack = vec![self.entry];
        while let Some(block) = stack.pop() {
            if visited.contains(&block) {
                continue;
            }
            visited.push(block);
            for succ in self.successors(block) {
                stack.push(succ);
            }
        }
        visited
    }
}
