# JSIR — JavaScript Intermediate Representation

A high-level IR for JavaScript, inspired by LLVM IR concepts but adapted for JS semantics.

Based on the [JSIR RFC](https://discourse.llvm.org/t/rfc-jsir-a-high-level-ir-for-javascript/90456).

## What it does

- **Side effect analysis** — classify functions as pure/impure, track reads/writes to globals, closures, and properties
- **Dead code detection** — find unreachable code after return/throw statements
- **Cyclomatic complexity** — measure per-function complexity
- **Scope chain modeling** — explicit closure captures (by-ref / by-value)
- **Control flow graph** — basic blocks with typed edges and terminators
- **Data flow** — use-def chains and reaching definitions

## Usage

```bash
cargo install --path crates/jsir-cli

jsir analyze file.js
```

Output is JSON:

```json
{
  "file": "file.js",
  "functions": [
    {
      "name": "example",
      "line": 1,
      "params": ["x", "y"],
      "effects": ["pure"],
      "complexity": 1,
      "captures": [],
      "purity": "pure"
    }
  ],
  "dead_code": [],
  "exports": ["example"],
  "dependencies": []
}
```

## Project Structure

```
crates/
├── jsir-core/       — IR data structures (nodes, CFG, scopes, types, effects)
├── jsir-lowering/   — oxc AST → JSIR conversion
├── jsir-analysis/   — Analysis passes (dataflow, effects, dead code, complexity)
└── jsir-cli/        — CLI binary (jsir analyze → JSON)
```

## Building

```bash
cargo build
cargo test
```

## License

MIT OR Apache-2.0
