// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: main module
// @purpose: core implementation for main
// @timestamp: 2026-12-08

// [`main`]
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("version") | Some("-V") | Some("--version") => {
            println!("{}", origin::VERSION);
        }
        Some("selftest") => {
            println!("{}", serde_json::to_string_pretty(&origin::l0::manifest()).unwrap());
        }
        _ => {
            let port: u16 = std::env::var("ORIGIN_PORT")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(8080);
            eprintln!("origind {} listening on :{port}", origin::VERSION);
            if let Err(e) = origin::serve(port) {
                eprintln!("origind: {e}");
                std::process::exit(1);
            }
        }
    }
}
