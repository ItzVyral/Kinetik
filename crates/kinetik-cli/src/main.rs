//! `kinetik-cli` : rendu headless (`kinetik-cli render projet.kinetik -o out.mp4`).
//! Squelette : la commande `render` arrive en phase 2.

use std::process::ExitCode;

const USAGE: &str = "usage : kinetik-cli <commande>\n\ncommandes :\n  --version   affiche la version\n  --help      affiche cette aide";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("--version" | "-V") => {
            println!("kinetik-cli {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        None | Some("--help" | "-h") => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        Some(other) => {
            eprintln!("commande inconnue : {other}\n\n{USAGE}");
            ExitCode::from(2)
        }
    }
}
