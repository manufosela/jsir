# JSIR — JavaScript Intermediate Representation

[![CI](https://github.com/manufosela/jsir/actions/workflows/ci.yml/badge.svg)](https://github.com/manufosela/jsir/actions/workflows/ci.yml)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%2FApache--2.0-blue.svg)](LICENSE-MIT)

A high-level IR for JavaScript static analysis. Like LLVM IR, but for JS.

Based on the [JSIR RFC](https://discourse.llvm.org/t/rfc-jsir-a-high-level-ir-for-javascript/90456).

## What it does

JSIR parses JavaScript source code and produces a structured analysis:

| Analysis | Description |
|----------|-------------|
| **Side effect classification** | Classify each function as pure or impure. Track reads/writes to globals, properties, and closures |
| **Dead code detection** | Find unreachable code after `return` or `throw` statements |
| **Cyclomatic complexity** | Measure per-function complexity (branches, ternaries, `&&`/`||`) |
| **Dependency extraction** | List all `import` sources (npm packages and local files) |
| **Export tracking** | List all named and default exports |
| **Scope chain modeling** | Explicit closure captures (by-ref / by-value) |
| **Control flow graph** | Basic blocks with typed edges and terminators |

## Installation

### From source (requires Rust)

```bash
cargo install --path crates/jsir-cli
```

### From GitHub Releases

Download the precompiled binary for your platform from [Releases](https://github.com/manufosela/jsir/releases):

| Platform | File |
|----------|------|
| Linux x64 | `jsir-x86_64-unknown-linux-gnu.tar.gz` |
| macOS Intel | `jsir-x86_64-apple-darwin.tar.gz` |
| macOS Apple Silicon | `jsir-aarch64-apple-darwin.tar.gz` |
| Windows x64 | `jsir-x86_64-pc-windows-msvc.zip` |

```bash
# Linux/macOS example
tar xzf jsir-x86_64-unknown-linux-gnu.tar.gz
chmod +x jsir
./jsir analyze file.js
```

## Usage

```bash
jsir analyze <file.js>
```

The output is JSON with the full analysis report.

## Example

Given this JavaScript file (`examples/express-api.js`):

```javascript
import jwt from 'jsonwebtoken';

const SECRET = process.env.JWT_SECRET;

function sanitizeEmail(email) {
  return email.trim().toLowerCase();
}

function calculateDiscount(price, tier) {
  if (tier === 'gold') return price * 0.2;
  else if (tier === 'silver') return price * 0.1;
  return 0;
}

export async function authenticate(req, res, next) {
  const token = req.headers.authorization;
  if (!token) throw new Error('Unauthorized');
  const decoded = jwt.verify(token, SECRET);
  req.user = decoded;
  next();
}

export function processOrder(order, user) {
  const discount = calculateDiscount(order.total, user.tier);
  const tax = order.total * 0.21;
  const shipping = order.weight > 5 ? 9.99 : order.weight > 2 ? 4.99 : 0;
  if (order.items.length === 0) throw new Error('Empty order');
  return { subtotal: order.total, discount, tax, shipping };
}

function legacyHandler(req, res) {
  return res.status(200).json({ ok: true });
  console.log('This never executes');  // dead code
}
```

Running `jsir analyze examples/express-api.js` produces:

```json
{
  "file": "examples/express-api.js",
  "functions": [
    {
      "name": "sanitizeEmail",
      "line": 9,
      "params": ["email"],
      "effects": ["calls_unknown"],
      "complexity": 1,
      "purity": "impure"
    },
    {
      "name": "calculateDiscount",
      "line": 14,
      "params": ["price", "tier"],
      "effects": ["pure"],
      "complexity": 3,
      "purity": "pure"
    },
    {
      "name": "authenticate",
      "line": 24,
      "params": ["req", "res", "next"],
      "effects": [
        "throws",
        "calls_unknown",
        "reads_global:jwt.verify",
        "reads_property:authorization",
        "writes_property:user"
      ],
      "complexity": 2,
      "purity": "impure"
    },
    {
      "name": "processOrder",
      "line": 61,
      "params": ["order", "user"],
      "effects": [
        "throws",
        "calls_unknown",
        "reads_property:total",
        "reads_property:tier",
        "reads_property:weight"
      ],
      "complexity": 4,
      "purity": "impure"
    },
    {
      "name": "legacyHandler",
      "line": 54,
      "params": ["req", "res"],
      "effects": ["calls_unknown", "reads_global:console.log"],
      "complexity": 1,
      "purity": "impure"
    }
  ],
  "dead_code": [
    { "lines": [56, 57], "reason": "unreachable_after_return" }
  ],
  "exports": ["authenticate", "processOrder", "default"],
  "dependencies": ["express", "pg", "jsonwebtoken"]
}
```

Key insights from the output:

- **`calculateDiscount`** is the only **pure** function (no side effects)
- **`authenticate`** reads `jwt.verify`, writes `req.user`, and can throw
- **`processOrder`** has the highest complexity (4) due to nested ternaries and conditionals
- **`legacyHandler`** has **dead code** on lines 56-57 (unreachable after return)
- Dependencies: `express`, `pg`, `jsonwebtoken`

## Architecture

```
jsir/
├── crates/
│   ├── jsir-core/         Core IR data structures
│   │   ├── node.rs        IR nodes: Function, Block, Statement, Expr, Place
│   │   ├── cfg.rs         Control Flow Graph (basic blocks + edges)
│   │   ├── scope.rs       Scope chain + closure captures
│   │   ├── types.rs       Type lattice (unknown, string, number, object, etc.)
│   │   └── effects.rs     Side effect classification (Pure, Reads, Writes, Throws)
│   │
│   ├── jsir-lowering/     oxc AST to JSIR conversion
│   │   └── lower.rs       AST visitor that builds the IR
│   │
│   ├── jsir-analysis/     Analysis passes
│   │   ├── effects.rs     Side effect analysis per function
│   │   ├── dead_code.rs   Unreachable code detection
│   │   ├── complexity.rs  Cyclomatic complexity per function
│   │   └── dataflow.rs    Use-def chains, reaching definitions
│   │
│   └── jsir-cli/          CLI binary
│       └── main.rs        jsir analyze <file> -> JSON output
│
├── examples/              Sample JS files for testing
└── .github/workflows/     CI + Release automation
```

### How it works

```
  JavaScript source
        |
        v
  ┌─────────────┐
  │  oxc_parser  │  Parse JS into AST
  └──────┬───────┘
         v
  ┌─────────────┐
  │  jsir-lower  │  Lower AST to IR (functions, blocks, stmts, exprs)
  └──────┬───────┘
         v
  ┌─────────────────┐
  │  jsir-analysis   │  Run analysis passes over the IR
  │  - effects       │  Classify pure/impure, track reads/writes
  │  - dead_code     │  Find unreachable statements
  │  - complexity    │  Count decision points per function
  └──────┬───────────┘
         v
     JSON output
```

## Building from source

```bash
git clone https://github.com/manufosela/jsir.git
cd jsir
cargo build --release
./target/release/jsir analyze examples/express-api.js
```

## Running tests

```bash
cargo test
```

41 tests across 3 crates:
- **jsir-core** (14): IR data structures, effect sets, scope resolution, CFG
- **jsir-lowering** (13): parsing, function detection, line numbers, exports, imports
- **jsir-analysis** (14): purity classification, effect detection, complexity metrics

## License

Dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
