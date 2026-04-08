#[cfg(test)]
mod tests {
    use crate::complexity::cyclomatic_complexity;
    use crate::effects::{analyze_function_effects, classify_purity, format_effects};
    use jsir_lowering::lower_source;

    fn effects_of(src: &str) -> Vec<String> {
        let module = lower_source(src);
        let func = &module.functions[0];
        let effects = analyze_function_effects(&module, func);
        format_effects(&effects)
    }

    fn purity_of(src: &str) -> &'static str {
        let module = lower_source(src);
        let func = &module.functions[0];
        let effects = analyze_function_effects(&module, func);
        classify_purity(&effects)
    }

    fn complexity_of(src: &str) -> u32 {
        let module = lower_source(src);
        let func = &module.functions[0];
        cyclomatic_complexity(&module, func)
    }

    // === Effect Analysis Tests ===

    #[test]
    fn pure_function() {
        assert_eq!(purity_of("function add(a, b) { return a + b; }"), "pure");
    }

    #[test]
    fn impure_global_read() {
        let effects = effects_of("function f() { return process.env.NODE_ENV; }");
        assert!(effects.iter().any(|e| e.contains("reads_global")));
    }

    #[test]
    fn impure_console_log() {
        let effects = effects_of("function f() { console.log('hi'); }");
        assert!(effects.contains(&"calls_unknown".to_string()));
        assert!(effects.iter().any(|e| e.contains("console.log")));
    }

    #[test]
    fn impure_property_write() {
        let effects = effects_of("function f(obj) { obj.x = 1; }");
        assert!(effects.iter().any(|e| e.contains("writes_property")));
    }

    #[test]
    fn impure_global_write() {
        let effects = effects_of("function f() { window.x = 1; }");
        assert!(effects
            .iter()
            .any(|e| e.contains("writes") || e.contains("calls")));
    }

    #[test]
    fn impure_method_call() {
        let effects = effects_of("function f() { jwt.verify('token', 'secret'); }");
        assert!(effects.contains(&"calls_unknown".to_string()));
        assert!(effects.iter().any(|e| e.contains("jwt.verify")));
    }

    #[test]
    fn purity_with_only_params() {
        assert_eq!(
            purity_of("function f(a, b) { return a > b ? a : b; }"),
            "pure"
        );
    }

    // === Complexity Tests ===

    #[test]
    fn complexity_linear() {
        assert_eq!(complexity_of("function f() { return 1; }"), 1);
    }

    #[test]
    fn complexity_single_if() {
        assert_eq!(
            complexity_of("function f(x) { if (x > 0) { return 1; } return 0; }"),
            2
        );
    }

    #[test]
    fn complexity_if_else() {
        assert_eq!(
            complexity_of("function f(x) { if (x > 0) { return 1; } else { return 0; } }"),
            2
        );
    }

    #[test]
    fn complexity_logical_and() {
        assert_eq!(complexity_of("function f(a, b) { return a && b; }"), 2);
    }

    #[test]
    fn complexity_ternary() {
        assert_eq!(
            complexity_of("function f(x) { return x > 0 ? 'pos' : 'neg'; }"),
            2
        );
    }

    #[test]
    fn complexity_nested_if() {
        let c = complexity_of("function f(a, b) { if (a) { if (b) { return 1; } } return 0; }");
        assert!(c >= 3, "nested if should have complexity >= 3, got {c}");
    }

    #[test]
    fn complexity_multiple_logical() {
        let c = complexity_of("function f(a, b, c) { return a && b || c; }");
        assert_eq!(c, 3); // 1 base + 1 && + 1 ||
    }
}
