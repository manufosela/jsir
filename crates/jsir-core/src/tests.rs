#[cfg(test)]
mod tests {
    use crate::*;

    #[test]
    fn ir_module_new_is_empty() {
        let module = IrModule::new();
        assert!(module.functions.is_empty());
        assert!(module.blocks.is_empty());
        assert!(module.statements.is_empty());
        assert!(module.expressions.is_empty());
    }

    #[test]
    fn add_and_get_expression() {
        let mut module = IrModule::new();
        let id = module.add_expression(Expr::Literal(Literal::Number(42.0)));
        assert_eq!(id.0, 0);
        let expr = module.get_expr(id).unwrap();
        assert!(matches!(expr, Expr::Literal(Literal::Number(n)) if *n == 42.0));
    }

    #[test]
    fn add_and_get_block() {
        let mut module = IrModule::new();
        let block = Block {
            id: BlockId(0),
            stmts: vec![],
            terminator: Terminator::None,
            start_line: 1,
        };
        module.add_block(block);
        assert!(module.get_block(BlockId(0)).is_some());
        assert!(module.get_block(BlockId(99)).is_none());
    }

    #[test]
    fn effect_set_pure() {
        let effects = EffectSet::pure();
        assert!(effects.is_pure());
        assert!(!effects.has_side_effects());
    }

    #[test]
    fn effect_set_impure() {
        let mut effects = EffectSet::new();
        effects.add(Effect::WritesGlobal("x".to_string()));
        assert!(!effects.is_pure());
        assert!(effects.has_side_effects());
        assert!(effects.writes_global("x"));
        assert!(!effects.reads_global("x"));
    }

    #[test]
    fn effect_set_no_duplicates() {
        let mut effects = EffectSet::new();
        effects.add(Effect::CallsUnknown);
        effects.add(Effect::CallsUnknown);
        assert_eq!(effects.effects.len(), 1);
    }

    #[test]
    fn effect_set_merge() {
        let mut a = EffectSet::new();
        a.add(Effect::ReadsGlobal("x".to_string()));
        let mut b = EffectSet::new();
        b.add(Effect::WritesGlobal("y".to_string()));
        a.merge(&b);
        assert!(a.reads_global("x"));
        assert!(a.writes_global("y"));
    }

    #[test]
    fn scope_chain_resolve() {
        let mut chain = ScopeChain::new();
        let scope = chain.push_scope(ScopeKind::Function);
        chain.add_binding(
            scope,
            Binding {
                var: VarId(0),
                name: "x".to_string(),
                kind: BindingKind::Const,
            },
        );
        assert_eq!(chain.resolve(scope, "x"), Some(VarId(0)));
        assert_eq!(chain.resolve(scope, "y"), None);
    }

    #[test]
    fn scope_chain_parent_resolution() {
        let mut chain = ScopeChain::new();
        chain.add_binding(
            0,
            Binding {
                var: VarId(0),
                name: "global_var".to_string(),
                kind: BindingKind::Var,
            },
        );
        let inner = chain.push_scope(ScopeKind::Function);
        // Should resolve from parent
        assert_eq!(chain.resolve(inner, "global_var"), Some(VarId(0)));
    }

    #[test]
    fn js_type_is_primitive() {
        assert!(JsType::Number.is_primitive());
        assert!(JsType::String.is_primitive());
        assert!(!JsType::Object.is_primitive());
        assert!(!JsType::Unknown.is_primitive());
    }

    #[test]
    fn js_type_join() {
        let a = JsType::Number;
        let b = JsType::Number;
        assert_eq!(a.join(&b), JsType::Number);

        let c = JsType::String;
        assert!(matches!(a.join(&c), JsType::Union(_)));
    }

    #[test]
    fn cfg_successors_predecessors() {
        let mut cfg = ControlFlowGraph::new(BlockId(0));
        cfg.add_edge(BlockId(0), BlockId(1), EdgeKind::Unconditional);
        cfg.add_edge(BlockId(0), BlockId(2), EdgeKind::ConditionalTrue);

        assert_eq!(cfg.successors(BlockId(0)).len(), 2);
        assert_eq!(cfg.predecessors(BlockId(1)), vec![BlockId(0)]);
    }

    #[test]
    fn cfg_reachable_blocks() {
        let mut cfg = ControlFlowGraph::new(BlockId(0));
        cfg.add_edge(BlockId(0), BlockId(1), EdgeKind::Unconditional);
        cfg.add_edge(BlockId(1), BlockId(2), EdgeKind::Unconditional);
        // BlockId(3) is not connected

        let reachable = cfg.reachable_blocks();
        assert!(reachable.contains(&BlockId(0)));
        assert!(reachable.contains(&BlockId(1)));
        assert!(reachable.contains(&BlockId(2)));
        assert!(!reachable.contains(&BlockId(3)));
    }

    #[test]
    fn function_blocks_includes_all() {
        let mut module = IrModule::new();
        let b0 = BlockId(0);
        let b1 = BlockId(1);
        module.add_block(Block {
            id: b0,
            stmts: vec![],
            terminator: Terminator::None,
            start_line: 1,
        });
        module.add_block(Block {
            id: b1,
            stmts: vec![],
            terminator: Terminator::None,
            start_line: 5,
        });

        let func = Function {
            id: FuncId(0),
            name: Some("test".to_string()),
            params: vec![],
            body: b0,
            all_blocks: vec![b0, b1],
            is_async: false,
            is_generator: false,
            captures: vec![],
            effects: EffectSet::new(),
            line: 1,
        };
        module.add_function(func);

        let blocks = module.function_blocks(&module.functions[0]);
        assert_eq!(blocks.len(), 2);
    }
}
