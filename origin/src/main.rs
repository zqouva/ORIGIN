//! `origind` — the ORIGIN service.
//!
//! Generation 0 of the service layer is the thinnest thing that can carry the
//! substrate: one HTTP listener, one router, no async runtime. Everything the
//! router exposes has to be expressible in `origin::l0`.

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
