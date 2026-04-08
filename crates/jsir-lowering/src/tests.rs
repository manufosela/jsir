#[cfg(test)]
mod tests {
    use crate::lower_source;
    use jsir_core::*;

    fn analyze(src: &str) -> IrModule {
        lower_source(src)
    }

    #[test]
    fn parse_empty_file() {
        let module = analyze("");
        assert!(module.functions.is_empty());
        assert!(module.exports.is_empty());
    }

    #[test]
    fn parse_simple_function() {
        let module = analyze("function hello() { return 42; }");
        assert_eq!(module.functions.len(), 1);
        assert_eq!(module.functions[0].name.as_deref(), Some("hello"));
        assert_eq!(module.functions[0].params.len(), 0);
    }

    #[test]
    fn parse_function_with_params() {
        let module = analyze("function add(a, b) { return a + b; }");
        assert_eq!(module.functions[0].params.len(), 2);
        assert_eq!(module.functions[0].params[0].name, "a");
        assert_eq!(module.functions[0].params[1].name, "b");
    }

    #[test]
    fn parse_arrow_function() {
        let module = analyze("const f = (x) => x * 2;");
        assert_eq!(module.functions.len(), 1);
        assert!(module.functions[0].name.is_none()); // anonymous
        assert_eq!(module.functions[0].params.len(), 1);
    }

    #[test]
    fn parse_exports() {
        let module = analyze("export function foo() {} export const bar = 1;");
        assert!(module.exports.contains(&"foo".to_string()));
        assert!(module.exports.contains(&"bar".to_string()));
    }

    #[test]
    fn parse_imports() {
        let module = analyze("import fs from 'fs'; import { join } from 'path';");
        assert!(module.dependencies.contains(&"fs".to_string()));
        assert!(module.dependencies.contains(&"path".to_string()));
    }

    #[test]
    fn parse_default_export() {
        let module = analyze("export default function main() {}");
        assert!(module.exports.contains(&"default".to_string()));
    }

    #[test]
    fn line_numbers_correct() {
        let src = "// comment\nfunction a() {}\n\nfunction b() {}";
        let module = analyze(src);
        assert_eq!(module.functions[0].line, 2);
        assert_eq!(module.functions[1].line, 4);
    }

    #[test]
    fn function_body_has_statements() {
        let module = analyze("function f() { const x = 1; const y = 2; return x + y; }");
        let func = &module.functions[0];
        // Statements should be in the function's blocks (body or flushed blocks)
        let total_stmts: usize = module
            .function_blocks(func)
            .iter()
            .map(|b| b.stmts.len())
            .sum();
        assert!(
            total_stmts >= 2,
            "function should have at least 2 stmts across blocks, got {total_stmts}"
        );
    }

    #[test]
    fn async_function_detected() {
        let module = analyze("async function fetch() { await Promise.resolve(); }");
        assert!(module.functions[0].is_async);
    }

    #[test]
    fn lowering_var_declarations() {
        let module = analyze("function f() { let x = 1; const y = 'hello'; var z; }");
        let stmts: Vec<_> = module.statements.iter().collect();
        assert!(stmts.len() >= 3);
        // Check that at least one is a VarDecl
        assert!(stmts.iter().any(|s| matches!(s, Statement::VarDecl { .. })));
    }

    #[test]
    fn lowering_if_creates_branch() {
        let module = analyze("function f(x) { if (x > 0) { return 1; } return 0; }");
        // Should have at least one block with a Branch terminator
        let has_branch = module
            .blocks
            .iter()
            .any(|b| matches!(b.terminator, Terminator::Branch { .. }));
        assert!(has_branch, "should have a branch block for if statement");
    }

    #[test]
    fn lowering_try_catch_creates_blocks() {
        let module =
            analyze("function f() { try { throw new Error(); } catch(e) { console.log(e); } }");
        let func = &module.functions[0];
        assert!(
            func.all_blocks.len() >= 2,
            "try-catch should create multiple blocks"
        );
    }
}
