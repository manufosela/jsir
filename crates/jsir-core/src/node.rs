use serde::{Deserialize, Serialize};

use crate::effects::EffectSet;
use crate::scope::Capture;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct FuncId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct BlockId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct StmtId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ExprId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ParamId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct VarId(pub u32);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Function {
    pub id: FuncId,
    pub name: Option<String>,
    pub params: Vec<Param>,
    pub body: BlockId,
    pub all_blocks: Vec<BlockId>,
    pub is_async: bool,
    pub is_generator: bool,
    pub captures: Vec<Capture>,
    pub effects: EffectSet,
    pub line: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Param {
    pub id: ParamId,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Block {
    pub id: BlockId,
    pub stmts: Vec<StmtId>,
    pub terminator: Terminator,
    pub start_line: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Terminator {
    Return {
        value: Option<ExprId>,
    },
    Branch {
        condition: ExprId,
        then_block: BlockId,
        else_block: Option<BlockId>,
    },
    Jump(BlockId),
    Throw {
        value: ExprId,
    },
    None,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Statement {
    Assign {
        target: Place,
        value: ExprId,
        line: u32,
    },
    Expr(ExprId, u32),
    VarDecl {
        var: VarId,
        name: String,
        init: Option<ExprId>,
        line: u32,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Place {
    Local(VarId),
    Property { object: ExprId, property: String },
    Global(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Expr {
    Literal(Literal),
    VarRef(VarId),
    GlobalRef(String),
    Call {
        callee: Box<Expr>,
        args: Vec<ExprId>,
    },
    PropertyAccess {
        object: ExprId,
        property: String,
    },
    BinaryOp {
        op: BinOp,
        left: ExprId,
        right: ExprId,
    },
    UnaryOp {
        op: UnOp,
        operand: ExprId,
    },
    Function(FuncId),
    Array(Vec<ExprId>),
    Object(Vec<(String, ExprId)>),
    Ternary {
        condition: ExprId,
        consequent: ExprId,
        alternate: ExprId,
    },
    Assign {
        target: Box<Place>,
        value: ExprId,
    },
    Await(ExprId),
    Yield(ExprId),
    New {
        callee: ExprId,
        args: Vec<ExprId>,
    },
    TemplateLiteral {
        quasis: Vec<String>,
        exprs: Vec<ExprId>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Literal {
    Number(f64),
    String(String),
    Boolean(bool),
    Null,
    Undefined,
    Regex(String, String),
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Pow,
    Eq,
    Ne,
    StrictEq,
    StrictNe,
    Lt,
    Gt,
    Le,
    Ge,
    And,
    Or,
    Coalesce,
    BitAnd,
    BitOr,
    BitXor,
    Shl,
    Shr,
    Ushr,
    In,
    InstanceOf,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub enum UnOp {
    Neg,
    Not,
    BitNot,
    TypeOf,
    Void,
    Delete,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IrModule {
    pub functions: Vec<Function>,
    pub blocks: Vec<Block>,
    pub statements: Vec<Statement>,
    pub expressions: Vec<Expr>,
    pub exports: Vec<String>,
    pub dependencies: Vec<String>,
}

impl IrModule {
    pub fn new() -> Self {
        Self {
            functions: Vec::new(),
            blocks: Vec::new(),
            statements: Vec::new(),
            expressions: Vec::new(),
            exports: Vec::new(),
            dependencies: Vec::new(),
        }
    }

    pub fn add_function(&mut self, func: Function) -> FuncId {
        let id = func.id;
        self.functions.push(func);
        id
    }

    pub fn add_block(&mut self, block: Block) -> BlockId {
        let id = block.id;
        self.blocks.push(block);
        id
    }

    pub fn add_statement(&mut self, stmt: Statement) -> StmtId {
        let id = StmtId(self.statements.len() as u32);
        self.statements.push(stmt);
        id
    }

    pub fn add_expression(&mut self, expr: Expr) -> ExprId {
        let id = ExprId(self.expressions.len() as u32);
        self.expressions.push(expr);
        id
    }

    pub fn get_block(&self, id: BlockId) -> Option<&Block> {
        self.blocks.iter().find(|b| b.id == id)
    }

    pub fn get_function(&self, id: FuncId) -> Option<&Function> {
        self.functions.iter().find(|f| f.id == id)
    }

    pub fn get_expr(&self, id: ExprId) -> Option<&Expr> {
        self.expressions.get(id.0 as usize)
    }

    pub fn get_stmt(&self, id: StmtId) -> Option<&Statement> {
        self.statements.get(id.0 as usize)
    }

    pub fn function_blocks(&self, func: &Function) -> Vec<&Block> {
        func.all_blocks
            .iter()
            .filter_map(|id| self.get_block(*id))
            .collect()
    }

    pub fn function_all_stmts(&self, func: &Function) -> Vec<&Statement> {
        self.function_blocks(func)
            .iter()
            .flat_map(|block| block.stmts.iter().filter_map(|sid| self.get_stmt(*sid)))
            .collect()
    }

    pub fn function_all_expr_ids(&self, func: &Function) -> Vec<ExprId> {
        let mut expr_ids = Vec::new();
        for stmt in self.function_all_stmts(func) {
            match stmt {
                Statement::Assign { value, .. } => expr_ids.push(*value),
                Statement::Expr(eid, _) => expr_ids.push(*eid),
                Statement::VarDecl { init, .. } => {
                    if let Some(eid) = init {
                        expr_ids.push(*eid);
                    }
                }
            }
        }
        // Also collect from terminators
        for block in self.function_blocks(func) {
            match &block.terminator {
                Terminator::Return { value: Some(eid) } => expr_ids.push(*eid),
                Terminator::Throw { value } => expr_ids.push(*value),
                Terminator::Branch { condition, .. } => expr_ids.push(*condition),
                _ => {}
            }
        }
        expr_ids
    }
}

impl Default for IrModule {
    fn default() -> Self {
        Self::new()
    }
}
