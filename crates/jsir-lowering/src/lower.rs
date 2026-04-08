use jsir_core::{
    BinOp, Binding, BindingKind, Block, BlockId, EffectSet, Expr, ExprId, FuncId,
    Function, IrModule, Literal, Param, ParamId, Place, ScopeChain, ScopeKind, StmtId,
    Terminator, UnOp, VarId,
};
use jsir_core::Statement as IrStatement;

use oxc_allocator::Allocator;
use oxc_ast::ast::{
    self, Argument, ArrayExpressionElement, ArrowFunctionExpression, AssignmentTarget,
    BindingPattern, BindingPatternKind, Declaration, ExportDefaultDeclarationKind, Expression,
    ForStatementInit, IfStatement, LogicalOperator, ObjectPropertyKind, Program, PropertyKey,
    VariableDeclaration, VariableDeclarationKind,
};
use oxc_parser::Parser;
use oxc_span::SourceType;

pub struct LoweringContext {
    module: IrModule,
    scope_chain: ScopeChain,
    next_func_id: u32,
    next_block_id: u32,
    next_var_id: u32,
    next_param_id: u32,
    current_scope: u32,
}

impl LoweringContext {
    fn new() -> Self {
        Self {
            module: IrModule::new(),
            scope_chain: ScopeChain::new(),
            next_func_id: 0,
            next_block_id: 0,
            next_var_id: 0,
            next_param_id: 0,
            current_scope: 0,
        }
    }

    fn alloc_func_id(&mut self) -> FuncId {
        let id = FuncId(self.next_func_id);
        self.next_func_id += 1;
        id
    }

    fn alloc_block_id(&mut self) -> BlockId {
        let id = BlockId(self.next_block_id);
        self.next_block_id += 1;
        id
    }

    fn alloc_var_id(&mut self) -> VarId {
        let id = VarId(self.next_var_id);
        self.next_var_id += 1;
        id
    }

    fn alloc_param_id(&mut self) -> ParamId {
        let id = ParamId(self.next_param_id);
        self.next_param_id += 1;
        id
    }

    fn lower_program(&mut self, program: &Program) {
        for stmt in &program.body {
            self.lower_statement(stmt);
        }
    }

    fn lower_statement(&mut self, stmt: &ast::Statement) {
        match stmt {
            ast::Statement::FunctionDeclaration(func) => {
                self.lower_function(func);
            }
            ast::Statement::VariableDeclaration(decl) => {
                self.lower_var_declaration(decl);
            }
            ast::Statement::ExpressionStatement(expr_stmt) => {
                self.lower_expression(&expr_stmt.expression);
            }
            ast::Statement::ReturnStatement(ret) => {
                let value = ret.argument.as_ref().map(|arg| self.lower_expression(arg));
                let block_id = self.alloc_block_id();
                self.module.add_block(Block {
                    id: block_id,
                    stmts: Vec::new(),
                    terminator: Terminator::Return { value },
                });
            }
            ast::Statement::IfStatement(if_stmt) => {
                self.lower_if_statement(if_stmt);
            }
            ast::Statement::WhileStatement(while_stmt) => {
                let condition = self.lower_expression(&while_stmt.test);
                let body_block = self.alloc_block_id();
                self.lower_statement(&while_stmt.body);
                let _branch_block = self.alloc_block_id();
                self.module.add_block(Block {
                    id: body_block,
                    stmts: Vec::new(),
                    terminator: Terminator::Branch {
                        condition,
                        then_block: body_block,
                        else_block: None,
                    },
                });
            }
            ast::Statement::ThrowStatement(throw) => {
                let value = self.lower_expression(&throw.argument);
                let block_id = self.alloc_block_id();
                self.module.add_block(Block {
                    id: block_id,
                    stmts: Vec::new(),
                    terminator: Terminator::Throw { value },
                });
            }
            ast::Statement::ExportNamedDeclaration(export) => {
                if let Some(decl) = &export.declaration {
                    self.lower_export_declaration(decl);
                }
                for spec in &export.specifiers {
                    let name = spec.exported.name().to_string();
                    self.module.exports.push(name);
                }
            }
            ast::Statement::ExportDefaultDeclaration(export) => {
                self.module.exports.push("default".to_string());
                match &export.declaration {
                    ExportDefaultDeclarationKind::FunctionDeclaration(func) => {
                        self.lower_function(func);
                    }
                    other => {
                        if let Some(expr) = other.as_expression() {
                            self.lower_expression(expr);
                        }
                    }
                }
            }
            ast::Statement::ImportDeclaration(import) => {
                let source = import.source.value.to_string();
                if !self.module.dependencies.contains(&source) {
                    self.module.dependencies.push(source);
                }
            }
            ast::Statement::BlockStatement(block) => {
                self.current_scope = self.scope_chain.push_scope(ScopeKind::Block);
                for s in &block.body {
                    self.lower_statement(s);
                }
            }
            ast::Statement::TryStatement(try_stmt) => {
                let try_block = self.alloc_block_id();
                self.module.add_block(Block {
                    id: try_block,
                    stmts: Vec::new(),
                    terminator: Terminator::None,
                });
                for s in &try_stmt.block.body {
                    self.lower_statement(s);
                }
                if let Some(handler) = &try_stmt.handler {
                    let _catch_block = self.alloc_block_id();
                    for s in &handler.body.body {
                        self.lower_statement(s);
                    }
                }
                if let Some(finalizer) = &try_stmt.finalizer {
                    let _finally_block = self.alloc_block_id();
                    for s in &finalizer.body {
                        self.lower_statement(s);
                    }
                }
            }
            ast::Statement::ForStatement(for_stmt) => {
                if let Some(init) = &for_stmt.init {
                    match init {
                        ForStatementInit::VariableDeclaration(decl) => {
                            self.lower_var_declaration(decl);
                        }
                        _ => {
                            if let Some(expr) = init.as_expression() {
                                self.lower_expression(expr);
                            }
                        }
                    }
                }
                self.lower_statement(&for_stmt.body);
            }
            _ => {}
        }
    }

    fn lower_function(&mut self, func: &ast::Function) -> FuncId {
        let func_id = self.alloc_func_id();
        let name = func.id.as_ref().map(|id| id.name.to_string());

        let prev_scope = self.current_scope;
        self.current_scope = self.scope_chain.push_scope(ScopeKind::Function);

        let mut params = Vec::new();
        for param in &func.params.items {
            let param_id = self.alloc_param_id();
            let param_name = self.extract_pattern_name(&param.pattern);
            let var_id = self.alloc_var_id();
            self.scope_chain.add_binding(
                self.current_scope,
                Binding {
                    var: var_id,
                    name: param_name.clone(),
                    kind: BindingKind::Param,
                },
            );
            params.push(Param {
                id: param_id,
                name: param_name,
            });
        }

        let body_block_id = self.alloc_block_id();
        let mut stmts = Vec::new();

        if let Some(body) = &func.body {
            for stmt in &body.statements {
                self.lower_statement(stmt);
                let stmt_id = StmtId(self.module.statements.len() as u32);
                stmts.push(stmt_id);
            }
        }

        self.module.add_block(Block {
            id: body_block_id,
            stmts,
            terminator: Terminator::None,
        });

        let line = func.span.start;

        let ir_func = Function {
            id: func_id,
            name,
            params,
            body: body_block_id,
            is_async: func.r#async,
            is_generator: func.generator,
            captures: Vec::new(),
            effects: EffectSet::new(),
            line,
        };

        self.module.add_function(ir_func);
        self.current_scope = prev_scope;
        func_id
    }

    fn lower_var_declaration(&mut self, decl: &VariableDeclaration) {
        let kind = match decl.kind {
            VariableDeclarationKind::Var => BindingKind::Var,
            VariableDeclarationKind::Let => BindingKind::Let,
            VariableDeclarationKind::Const => BindingKind::Const,
            _ => BindingKind::Var,
        };

        for declarator in &decl.declarations {
            let var_id = self.alloc_var_id();
            let name = self.extract_pattern_name(&declarator.id);
            self.scope_chain.add_binding(
                self.current_scope,
                Binding {
                    var: var_id,
                    name: name.clone(),
                    kind,
                },
            );

            let init = declarator
                .init
                .as_ref()
                .map(|expr| self.lower_expression(expr));

            self.module
                .add_statement(IrStatement::VarDecl { var: var_id, name, init });
        }
    }

    fn lower_if_statement(&mut self, if_stmt: &IfStatement) {
        let condition = self.lower_expression(&if_stmt.test);
        let then_block = self.alloc_block_id();
        self.lower_statement(&if_stmt.consequent);
        self.module.add_block(Block {
            id: then_block,
            stmts: Vec::new(),
            terminator: Terminator::None,
        });

        let else_block = if_stmt.alternate.as_ref().map(|alt| {
            let else_id = self.alloc_block_id();
            self.lower_statement(alt);
            self.module.add_block(Block {
                id: else_id,
                stmts: Vec::new(),
                terminator: Terminator::None,
            });
            else_id
        });

        let branch_block = self.alloc_block_id();
        self.module.add_block(Block {
            id: branch_block,
            stmts: Vec::new(),
            terminator: Terminator::Branch {
                condition,
                then_block,
                else_block,
            },
        });
    }

    fn lower_expression(&mut self, expr: &Expression) -> ExprId {
        match expr {
            Expression::NumericLiteral(lit) => {
                self.module
                    .add_expression(Expr::Literal(Literal::Number(lit.value)))
            }
            Expression::StringLiteral(lit) => self
                .module
                .add_expression(Expr::Literal(Literal::String(lit.value.to_string()))),
            Expression::BooleanLiteral(lit) => self
                .module
                .add_expression(Expr::Literal(Literal::Boolean(lit.value))),
            Expression::NullLiteral(_) => {
                self.module.add_expression(Expr::Literal(Literal::Null))
            }
            Expression::Identifier(ident) => {
                let name = ident.name.to_string();
                if let Some(var_id) = self.scope_chain.resolve(self.current_scope, &name) {
                    self.module.add_expression(Expr::VarRef(var_id))
                } else {
                    self.module.add_expression(Expr::GlobalRef(name))
                }
            }
            Expression::CallExpression(call) => {
                let callee = self.lower_expression(&call.callee);
                let args: Vec<ExprId> = call
                    .arguments
                    .iter()
                    .filter_map(|arg| {
                        if matches!(arg, Argument::SpreadElement(_)) {
                            None
                        } else {
                            Some(self.lower_expression(arg.as_expression()?))
                        }
                    })
                    .collect();
                let callee_expr =
                    self.module.get_expr(callee).cloned().unwrap_or(Expr::GlobalRef("unknown".to_string()));
                self.module.add_expression(Expr::Call {
                    callee: Box::new(callee_expr),
                    args,
                })
            }
            Expression::StaticMemberExpression(member) => {
                let object = self.lower_expression(&member.object);
                let property = member.property.name.to_string();
                self.module
                    .add_expression(Expr::PropertyAccess { object, property })
            }
            Expression::BinaryExpression(bin) => {
                let left = self.lower_expression(&bin.left);
                let right = self.lower_expression(&bin.right);
                let op = lower_binop(bin.operator);
                self.module
                    .add_expression(Expr::BinaryOp { op, left, right })
            }
            Expression::UnaryExpression(unary) => {
                let operand = self.lower_expression(&unary.argument);
                let op = lower_unop(unary.operator);
                self.module.add_expression(Expr::UnaryOp { op, operand })
            }
            Expression::AssignmentExpression(assign) => {
                let value = self.lower_expression(&assign.right);
                let target = self.lower_assignment_target(&assign.left);
                self.module.add_expression(Expr::Assign {
                    target: Box::new(target),
                    value,
                })
            }
            Expression::ArrowFunctionExpression(arrow) => {
                let func_id = self.lower_arrow_function(arrow);
                self.module.add_expression(Expr::Function(func_id))
            }
            Expression::FunctionExpression(func) => {
                let func_id = self.lower_function(func);
                self.module.add_expression(Expr::Function(func_id))
            }
            Expression::ArrayExpression(arr) => {
                let elements: Vec<ExprId> = arr
                    .elements
                    .iter()
                    .filter_map(|el| {
                        if matches!(el, ArrayExpressionElement::SpreadElement(_) | ArrayExpressionElement::Elision(_)) {
                            None
                        } else {
                            Some(self.lower_expression(el.as_expression()?))
                        }
                    })
                    .collect();
                self.module.add_expression(Expr::Array(elements))
            }
            Expression::ObjectExpression(obj) => {
                let properties: Vec<(String, ExprId)> = obj
                    .properties
                    .iter()
                    .filter_map(|prop| match prop {
                        ObjectPropertyKind::ObjectProperty(p) => {
                            let key = self.extract_property_key(&p.key);
                            let value = self.lower_expression(&p.value);
                            Some((key, value))
                        }
                        _ => None,
                    })
                    .collect();
                self.module.add_expression(Expr::Object(properties))
            }
            Expression::ConditionalExpression(cond) => {
                let condition = self.lower_expression(&cond.test);
                let consequent = self.lower_expression(&cond.consequent);
                let alternate = self.lower_expression(&cond.alternate);
                self.module.add_expression(Expr::Ternary {
                    condition,
                    consequent,
                    alternate,
                })
            }
            Expression::AwaitExpression(await_expr) => {
                let arg = self.lower_expression(&await_expr.argument);
                self.module.add_expression(Expr::Await(arg))
            }
            Expression::NewExpression(new_expr) => {
                let callee = self.lower_expression(&new_expr.callee);
                let args: Vec<ExprId> = new_expr
                    .arguments
                    .iter()
                    .filter_map(|arg| {
                        if matches!(arg, Argument::SpreadElement(_)) {
                            None
                        } else {
                            Some(self.lower_expression(arg.as_expression()?))
                        }
                    })
                    .collect();
                self.module
                    .add_expression(Expr::New { callee, args })
            }
            Expression::TemplateLiteral(tpl) => {
                let quasis: Vec<String> = tpl
                    .quasis
                    .iter()
                    .map(|q| q.value.raw.to_string())
                    .collect();
                let exprs: Vec<ExprId> = tpl
                    .expressions
                    .iter()
                    .map(|e| self.lower_expression(e))
                    .collect();
                self.module
                    .add_expression(Expr::TemplateLiteral { quasis, exprs })
            }
            Expression::LogicalExpression(logical) => {
                let left = self.lower_expression(&logical.left);
                let right = self.lower_expression(&logical.right);
                let op = match logical.operator {
                    LogicalOperator::And => BinOp::And,
                    LogicalOperator::Or => BinOp::Or,
                    LogicalOperator::Coalesce => BinOp::Coalesce,
                };
                self.module
                    .add_expression(Expr::BinaryOp { op, left, right })
            }
            _ => self
                .module
                .add_expression(Expr::Literal(Literal::Undefined)),
        }
    }

    fn lower_arrow_function(&mut self, arrow: &ArrowFunctionExpression) -> FuncId {
        let func_id = self.alloc_func_id();
        let prev_scope = self.current_scope;
        self.current_scope = self.scope_chain.push_scope(ScopeKind::Function);

        let mut params = Vec::new();
        for param in &arrow.params.items {
            let param_id = self.alloc_param_id();
            let name = self.extract_pattern_name(&param.pattern);
            let var_id = self.alloc_var_id();
            self.scope_chain.add_binding(
                self.current_scope,
                Binding {
                    var: var_id,
                    name: name.clone(),
                    kind: BindingKind::Param,
                },
            );
            params.push(Param {
                id: param_id,
                name,
            });
        }

        let body_block_id = self.alloc_block_id();

        for stmt in &arrow.body.statements {
            self.lower_statement(stmt);
        }

        self.module.add_block(Block {
            id: body_block_id,
            stmts: Vec::new(),
            terminator: Terminator::None,
        });

        let ir_func = Function {
            id: func_id,
            name: None,
            params,
            body: body_block_id,
            is_async: arrow.r#async,
            is_generator: false,
            captures: Vec::new(),
            effects: EffectSet::new(),
            line: arrow.span.start,
        };

        self.module.add_function(ir_func);
        self.current_scope = prev_scope;
        func_id
    }

    fn lower_assignment_target(&mut self, target: &AssignmentTarget) -> Place {
        match target {
            AssignmentTarget::AssignmentTargetIdentifier(ident) => {
                let name = ident.name.to_string();
                if let Some(var_id) = self.scope_chain.resolve(self.current_scope, &name) {
                    Place::Local(var_id)
                } else {
                    Place::Global(name)
                }
            }
            AssignmentTarget::StaticMemberExpression(member) => {
                let object = self.lower_expression(&member.object);
                Place::Property {
                    object,
                    property: member.property.name.to_string(),
                }
            }
            _ => Place::Global("unknown".to_string()),
        }
    }

    fn lower_export_declaration(&mut self, decl: &Declaration) {
        match decl {
            Declaration::FunctionDeclaration(func) => {
                if let Some(name) = func.id.as_ref() {
                    self.module.exports.push(name.name.to_string());
                }
                self.lower_function(func);
            }
            Declaration::VariableDeclaration(var_decl) => {
                for declarator in &var_decl.declarations {
                    let name = self.extract_pattern_name(&declarator.id);
                    self.module.exports.push(name);
                }
                self.lower_var_declaration(var_decl);
            }
            Declaration::ClassDeclaration(class) => {
                if let Some(name) = class.id.as_ref() {
                    self.module.exports.push(name.name.to_string());
                }
            }
            _ => {}
        }
    }

    fn extract_pattern_name(&self, pattern: &BindingPattern) -> String {
        match &pattern.kind {
            BindingPatternKind::BindingIdentifier(ident) => ident.name.to_string(),
            _ => "<destructured>".to_string(),
        }
    }

    fn extract_property_key(&self, key: &PropertyKey) -> String {
        match key {
            PropertyKey::StaticIdentifier(ident) => ident.name.to_string(),
            PropertyKey::StringLiteral(lit) => lit.value.to_string(),
            PropertyKey::NumericLiteral(lit) => lit.value.to_string(),
            _ => "<computed>".to_string(),
        }
    }
}

fn lower_binop(op: ast::BinaryOperator) -> BinOp {
    match op {
        ast::BinaryOperator::Addition => BinOp::Add,
        ast::BinaryOperator::Subtraction => BinOp::Sub,
        ast::BinaryOperator::Multiplication => BinOp::Mul,
        ast::BinaryOperator::Division => BinOp::Div,
        ast::BinaryOperator::Remainder => BinOp::Mod,
        ast::BinaryOperator::Exponential => BinOp::Pow,
        ast::BinaryOperator::Equality => BinOp::Eq,
        ast::BinaryOperator::Inequality => BinOp::Ne,
        ast::BinaryOperator::StrictEquality => BinOp::StrictEq,
        ast::BinaryOperator::StrictInequality => BinOp::StrictNe,
        ast::BinaryOperator::LessThan => BinOp::Lt,
        ast::BinaryOperator::GreaterThan => BinOp::Gt,
        ast::BinaryOperator::LessEqualThan => BinOp::Le,
        ast::BinaryOperator::GreaterEqualThan => BinOp::Ge,
        ast::BinaryOperator::BitwiseAnd => BinOp::BitAnd,
        ast::BinaryOperator::BitwiseOR => BinOp::BitOr,
        ast::BinaryOperator::BitwiseXOR => BinOp::BitXor,
        ast::BinaryOperator::ShiftLeft => BinOp::Shl,
        ast::BinaryOperator::ShiftRight => BinOp::Shr,
        ast::BinaryOperator::ShiftRightZeroFill => BinOp::Ushr,
        ast::BinaryOperator::In => BinOp::In,
        ast::BinaryOperator::Instanceof => BinOp::InstanceOf,
    }
}

fn lower_unop(op: ast::UnaryOperator) -> UnOp {
    match op {
        ast::UnaryOperator::UnaryNegation => UnOp::Neg,
        ast::UnaryOperator::LogicalNot => UnOp::Not,
        ast::UnaryOperator::BitwiseNot => UnOp::BitNot,
        ast::UnaryOperator::Typeof => UnOp::TypeOf,
        ast::UnaryOperator::Void => UnOp::Void,
        ast::UnaryOperator::Delete => UnOp::Delete,
        ast::UnaryOperator::UnaryPlus => UnOp::Neg, // simplification
    }
}

pub fn lower_source(source: &str) -> IrModule {
    let allocator = Allocator::default();
    let source_type = SourceType::mjs();
    let parser = Parser::new(&allocator, source, source_type);
    let result = parser.parse();

    let mut ctx = LoweringContext::new();
    ctx.lower_program(&result.program);
    ctx.module
}
