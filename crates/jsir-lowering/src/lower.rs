use jsir_core::Statement as IrStatement;
use jsir_core::{
    BinOp, Binding, BindingKind, Block, BlockId, EffectSet, Expr, ExprId, FuncId, Function,
    IrModule, Literal, Param, ParamId, Place, ScopeChain, ScopeKind, StmtId, Terminator, UnOp,
    VarId,
};

use oxc_allocator::Allocator;
use oxc_ast::ast::{
    self, Argument, ArrayExpressionElement, ArrowFunctionExpression, AssignmentTarget,
    BindingPattern, BindingPatternKind, Declaration, ExportDefaultDeclarationKind, Expression,
    ForStatementInit, IfStatement, LogicalOperator, ObjectPropertyKind, Program, PropertyKey,
    VariableDeclaration, VariableDeclarationKind,
};
use oxc_parser::Parser;
use oxc_span::SourceType;

pub struct LoweringContext<'s> {
    _source: &'s str,
    line_offsets: Vec<u32>,
    module: IrModule,
    scope_chain: ScopeChain,
    next_func_id: u32,
    next_block_id: u32,
    next_var_id: u32,
    next_param_id: u32,
    current_scope: u32,
    current_stmts: Vec<StmtId>,
    current_fn_blocks: Vec<BlockId>,
}

fn build_line_offsets(source: &str) -> Vec<u32> {
    let mut offsets = vec![0u32];
    for (i, ch) in source.bytes().enumerate() {
        if ch == b'\n' {
            offsets.push(i as u32 + 1);
        }
    }
    offsets
}

fn offset_to_line(line_offsets: &[u32], offset: u32) -> u32 {
    match line_offsets.binary_search(&offset) {
        Ok(i) => i as u32 + 1,
        Err(i) => i as u32,
    }
}

impl<'s> LoweringContext<'s> {
    fn new(source: &'s str) -> Self {
        let line_offsets = build_line_offsets(source);
        Self {
            _source: source,
            line_offsets,
            module: IrModule::new(),
            scope_chain: ScopeChain::new(),
            next_func_id: 0,
            next_block_id: 0,
            next_var_id: 0,
            next_param_id: 0,
            current_scope: 0,
            current_stmts: Vec::new(),
            current_fn_blocks: Vec::new(),
        }
    }

    fn line_of(&self, offset: u32) -> u32 {
        offset_to_line(&self.line_offsets, offset)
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

    fn emit_stmt(&mut self, stmt: IrStatement) -> StmtId {
        let id = self.module.add_statement(stmt);
        self.current_stmts.push(id);
        id
    }

    fn take_stmts(&mut self) -> Vec<StmtId> {
        std::mem::take(&mut self.current_stmts)
    }

    fn flush_block(&mut self, terminator: Terminator, start_line: u32) -> BlockId {
        let stmts = self.take_stmts();
        let block_id = self.alloc_block_id();
        self.module.add_block(Block {
            id: block_id,
            stmts,
            terminator,
            start_line,
        });
        self.current_fn_blocks.push(block_id);
        block_id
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
                let line = self.line_of(expr_stmt.span.start);
                let expr_id = self.lower_expression(&expr_stmt.expression);
                self.emit_stmt(IrStatement::Expr(expr_id, line));
            }
            ast::Statement::ReturnStatement(ret) => {
                let line = self.line_of(ret.span.start);
                let value = ret.argument.as_ref().map(|arg| self.lower_expression(arg));
                // Flush accumulated stmts into a block ending with Return
                self.flush_block(Terminator::Return { value }, line);
            }
            ast::Statement::IfStatement(if_stmt) => {
                self.lower_if_statement(if_stmt);
            }
            ast::Statement::WhileStatement(while_stmt) => {
                let line = self.line_of(while_stmt.span.start);
                let condition = self.lower_expression(&while_stmt.test);

                // Flush pre-loop stmts
                let loop_header_block = self.flush_block(Terminator::None, line);

                // Lower body into its own block
                let saved_stmts = self.take_stmts();
                self.lower_statement(&while_stmt.body);
                let body_block = self.flush_block(Terminator::Jump(loop_header_block), line);

                // Now fix the header to branch
                if let Some(header) = self
                    .module
                    .blocks
                    .iter_mut()
                    .find(|b| b.id == loop_header_block)
                {
                    header.terminator = Terminator::Branch {
                        condition,
                        then_block: body_block,
                        else_block: None,
                    };
                }

                self.current_stmts = saved_stmts;
            }
            ast::Statement::ForStatement(for_stmt) => {
                let line = self.line_of(for_stmt.span.start);
                if let Some(init) = &for_stmt.init {
                    match init {
                        ForStatementInit::VariableDeclaration(decl) => {
                            self.lower_var_declaration(decl);
                        }
                        _ => {
                            if let Some(expr) = init.as_expression() {
                                let eid = self.lower_expression(expr);
                                self.emit_stmt(IrStatement::Expr(eid, line));
                            }
                        }
                    }
                }
                // Lower test
                let condition = for_stmt.test.as_ref().map(|t| self.lower_expression(t));

                // Flush pre-loop stmts
                let loop_header = self.flush_block(Terminator::None, line);

                // Lower body
                let saved = self.take_stmts();
                self.lower_statement(&for_stmt.body);
                // Lower update
                if let Some(update) = &for_stmt.update {
                    let uid = self.lower_expression(update);
                    self.emit_stmt(IrStatement::Expr(uid, line));
                }
                let body_block = self.flush_block(Terminator::Jump(loop_header), line);

                if let Some(header) = self.module.blocks.iter_mut().find(|b| b.id == loop_header) {
                    if let Some(cond) = condition {
                        header.terminator = Terminator::Branch {
                            condition: cond,
                            then_block: body_block,
                            else_block: None,
                        };
                    } else {
                        header.terminator = Terminator::Jump(body_block);
                    }
                }
                self.current_stmts = saved;
            }
            ast::Statement::ThrowStatement(throw) => {
                let line = self.line_of(throw.span.start);
                let value = self.lower_expression(&throw.argument);
                self.flush_block(Terminator::Throw { value }, line);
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
                            let line = self.line_of(export.span.start);
                            let eid = self.lower_expression(expr);
                            self.emit_stmt(IrStatement::Expr(eid, line));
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
                let line = self.line_of(try_stmt.span.start);

                // Flush pre-try stmts
                let _pre_block = if !self.current_stmts.is_empty() {
                    Some(self.flush_block(Terminator::None, line))
                } else {
                    None
                };

                // Lower try body
                let saved = self.take_stmts();
                for s in &try_stmt.block.body {
                    self.lower_statement(s);
                }
                let _try_block = self.flush_block(Terminator::None, line);

                // Lower catch
                if let Some(handler) = &try_stmt.handler {
                    let catch_line = self.line_of(handler.span.start);
                    self.current_scope = self.scope_chain.push_scope(ScopeKind::Catch);
                    if let Some(param) = &handler.param {
                        let var_id = self.alloc_var_id();
                        let name = self.extract_pattern_name(&param.pattern);
                        self.scope_chain.add_binding(
                            self.current_scope,
                            Binding {
                                var: var_id,
                                name: name.clone(),
                                kind: BindingKind::CatchParam,
                            },
                        );
                    }
                    for s in &handler.body.body {
                        self.lower_statement(s);
                    }
                    let _catch_block = self.flush_block(Terminator::None, catch_line);
                }

                // Lower finally
                if let Some(finalizer) = &try_stmt.finalizer {
                    let finally_line = self.line_of(finalizer.span.start);
                    for s in &finalizer.body {
                        self.lower_statement(s);
                    }
                    let _finally_block = self.flush_block(Terminator::None, finally_line);
                }

                self.current_stmts = saved;
            }
            ast::Statement::ForInStatement(for_in) => {
                let line = self.line_of(for_in.span.start);
                let right = self.lower_expression(&for_in.right);
                self.emit_stmt(IrStatement::Expr(right, line));
                self.lower_statement(&for_in.body);
            }
            ast::Statement::ForOfStatement(for_of) => {
                let line = self.line_of(for_of.span.start);
                let right = self.lower_expression(&for_of.right);
                self.emit_stmt(IrStatement::Expr(right, line));
                self.lower_statement(&for_of.body);
            }
            ast::Statement::DoWhileStatement(do_while) => {
                let line = self.line_of(do_while.span.start);
                let saved = self.take_stmts();
                self.lower_statement(&do_while.body);
                let condition = self.lower_expression(&do_while.test);
                let _body_block = self.flush_block(
                    Terminator::Branch {
                        condition,
                        then_block: BlockId(0), // placeholder
                        else_block: None,
                    },
                    line,
                );
                self.current_stmts = saved;
            }
            ast::Statement::SwitchStatement(switch) => {
                let line = self.line_of(switch.span.start);
                let _disc = self.lower_expression(&switch.discriminant);
                for case in &switch.cases {
                    if let Some(test) = &case.test {
                        let _t = self.lower_expression(test);
                    }
                    for s in &case.consequent {
                        self.lower_statement(s);
                    }
                }
                let _ = line;
            }
            _ => {}
        }
    }

    fn lower_function(&mut self, func: &ast::Function) -> FuncId {
        let func_id = self.alloc_func_id();
        let name = func.id.as_ref().map(|id| id.name.to_string());
        let line = self.line_of(func.span.start);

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

        // Save parent state, start fresh for function body
        let saved_stmts = self.take_stmts();
        let saved_fn_blocks = std::mem::take(&mut self.current_fn_blocks);

        if let Some(body) = &func.body {
            for stmt in &body.statements {
                self.lower_statement(stmt);
            }
        }

        // Flush remaining stmts into the body block
        let body_stmts = self.take_stmts();
        let body_block_id = self.alloc_block_id();
        self.module.add_block(Block {
            id: body_block_id,
            stmts: body_stmts,
            terminator: Terminator::None,
            start_line: line,
        });
        self.current_fn_blocks.push(body_block_id);

        let all_blocks = std::mem::take(&mut self.current_fn_blocks);

        let ir_func = Function {
            id: func_id,
            name,
            params,
            body: body_block_id,
            all_blocks,
            is_async: func.r#async,
            is_generator: func.generator,
            captures: Vec::new(),
            effects: EffectSet::new(),
            line,
        };

        self.module.add_function(ir_func);
        self.current_scope = prev_scope;
        self.current_stmts = saved_stmts;
        self.current_fn_blocks = saved_fn_blocks;
        func_id
    }

    fn lower_arrow_function(&mut self, arrow: &ArrowFunctionExpression) -> FuncId {
        let func_id = self.alloc_func_id();
        let line = self.line_of(arrow.span.start);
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
            params.push(Param { id: param_id, name });
        }

        let saved_stmts = self.take_stmts();
        let saved_fn_blocks = std::mem::take(&mut self.current_fn_blocks);

        for stmt in &arrow.body.statements {
            self.lower_statement(stmt);
        }

        let body_stmts = self.take_stmts();
        let body_block_id = self.alloc_block_id();
        self.module.add_block(Block {
            id: body_block_id,
            stmts: body_stmts,
            terminator: Terminator::None,
            start_line: line,
        });
        self.current_fn_blocks.push(body_block_id);
        let all_blocks = std::mem::take(&mut self.current_fn_blocks);

        let ir_func = Function {
            id: func_id,
            name: None,
            params,
            body: body_block_id,
            all_blocks,
            is_async: arrow.r#async,
            is_generator: false,
            captures: Vec::new(),
            effects: EffectSet::new(),
            line,
        };

        self.module.add_function(ir_func);
        self.current_scope = prev_scope;
        self.current_stmts = saved_stmts;
        self.current_fn_blocks = saved_fn_blocks;
        func_id
    }

    fn lower_if_statement(&mut self, if_stmt: &IfStatement) {
        let line = self.line_of(if_stmt.span.start);
        let condition = self.lower_expression(&if_stmt.test);

        // Lower then branch
        let saved = self.take_stmts();
        self.lower_statement(&if_stmt.consequent);
        let then_block = self.flush_block(Terminator::None, line);

        // Lower else branch
        let else_block = if_stmt.alternate.as_ref().map(|alt| {
            self.lower_statement(alt);
            self.flush_block(Terminator::None, line)
        });

        // Create branch block with the pre-if stmts
        self.current_stmts = saved;
        self.flush_block(
            Terminator::Branch {
                condition,
                then_block,
                else_block,
            },
            line,
        );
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
            let line = self.line_of(declarator.span.start);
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

            self.emit_stmt(IrStatement::VarDecl {
                var: var_id,
                name,
                init,
                line,
            });
        }
    }

    fn lower_expression(&mut self, expr: &Expression) -> ExprId {
        match expr {
            Expression::NumericLiteral(lit) => self
                .module
                .add_expression(Expr::Literal(Literal::Number(lit.value))),
            Expression::StringLiteral(lit) => self
                .module
                .add_expression(Expr::Literal(Literal::String(lit.value.to_string()))),
            Expression::BooleanLiteral(lit) => self
                .module
                .add_expression(Expr::Literal(Literal::Boolean(lit.value))),
            Expression::NullLiteral(_) => self.module.add_expression(Expr::Literal(Literal::Null)),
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
                let callee_expr = self
                    .module
                    .get_expr(callee)
                    .cloned()
                    .unwrap_or(Expr::GlobalRef("unknown".to_string()));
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
            Expression::ComputedMemberExpression(member) => {
                let object = self.lower_expression(&member.object);
                let prop_expr = self.lower_expression(&member.expression);
                // Store as PropertyAccess with a placeholder name
                self.module.add_expression(Expr::PropertyAccess {
                    object,
                    property: format!("[expr:{}]", prop_expr.0),
                })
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
            Expression::UpdateExpression(_update) => {
                // UpdateExpression (++x, x++) - simplified as a read
                self.module
                    .add_expression(Expr::Literal(Literal::Number(0.0)))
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
                        if matches!(
                            el,
                            ArrayExpressionElement::SpreadElement(_)
                                | ArrayExpressionElement::Elision(_)
                        ) {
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
            Expression::YieldExpression(yield_expr) => {
                let arg = yield_expr
                    .argument
                    .as_ref()
                    .map(|a| self.lower_expression(a))
                    .unwrap_or_else(|| {
                        self.module
                            .add_expression(Expr::Literal(Literal::Undefined))
                    });
                self.module.add_expression(Expr::Yield(arg))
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
                self.module.add_expression(Expr::New { callee, args })
            }
            Expression::TemplateLiteral(tpl) => {
                let quasis: Vec<String> =
                    tpl.quasis.iter().map(|q| q.value.raw.to_string()).collect();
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
            Expression::SequenceExpression(seq) => {
                let mut last = self
                    .module
                    .add_expression(Expr::Literal(Literal::Undefined));
                for expr in &seq.expressions {
                    last = self.lower_expression(expr);
                }
                last
            }
            Expression::ThisExpression(_) => self
                .module
                .add_expression(Expr::GlobalRef("this".to_string())),
            Expression::ParenthesizedExpression(paren) => self.lower_expression(&paren.expression),
            _ => self
                .module
                .add_expression(Expr::Literal(Literal::Undefined)),
        }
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
        ast::UnaryOperator::UnaryPlus => UnOp::Neg,
    }
}

pub fn lower_source(source: &str) -> IrModule {
    let allocator = Allocator::default();
    let source_type = SourceType::mjs();
    let parser = Parser::new(&allocator, source, source_type);
    let result = parser.parse();

    let mut ctx = LoweringContext::new(source);
    ctx.lower_program(&result.program);
    ctx.module
}
