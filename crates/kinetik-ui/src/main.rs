//! Application de bureau Kinetik.

fn main() {
    let path = std::env::args_os().nth(1).map(std::path::PathBuf::from);
    if let Err(e) = kinetik_ui::app::run(path) {
        eprintln!("kinetik : {e}");
        std::process::exit(1);
    }
}
