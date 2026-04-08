use clap::Parser;
use serde_json::json;
use std::fs;
use std::process;

use jsir_analysis::complexity::cyclomatic_complexity;
use jsir_analysis::dead_code::detect_dead_code;
use jsir_analysis::effects::{analyze_function_effects, classify_purity, format_effects};
use jsir_lowering::lower_source;

#[derive(Parser)]
#[command(
    name = "jsir",
    about = "JSIR — JavaScript Intermediate Representation analyzer"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Parser)]
enum Commands {
    /// Analyze a JavaScript file and output JSON report
    Analyze {
        /// Path to the JavaScript file
        file: String,
    },
}

fn main() {
    let cli = Cli::parse();

    match cli.command {
        Commands::Analyze { file } => {
            let source = match fs::read_to_string(&file) {
                Ok(s) => s,
                Err(e) => {
                    eprintln!("Error reading {file}: {e}");
                    process::exit(1);
                }
            };

            let module = lower_source(&source);

            let functions: Vec<serde_json::Value> = module
                .functions
                .iter()
                .map(|func| {
                    let effects = analyze_function_effects(&module, func);
                    let complexity = cyclomatic_complexity(&module, func);
                    let purity = classify_purity(&effects);

                    json!({
                        "name": func.name.as_deref().unwrap_or("<anonymous>"),
                        "line": func.line,
                        "params": func.params.iter().map(|p| &p.name).collect::<Vec<_>>(),
                        "effects": format_effects(&effects),
                        "complexity": complexity,
                        "captures": func.captures.iter().map(|c| c.var.0).collect::<Vec<_>>(),
                        "purity": purity,
                    })
                })
                .collect();

            let dead_code = detect_dead_code(&module);

            let output = json!({
                "file": file,
                "functions": functions,
                "dead_code": dead_code,
                "exports": module.exports,
                "dependencies": module.dependencies,
            });

            println!("{}", serde_json::to_string_pretty(&output).unwrap());
        }
    }
}
