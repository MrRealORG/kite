// Playwright test adapter. Serve only bytes returned by the real Rust loader.
use std::io::{self, BufRead, Write};
fn main() {
    let path = std::env::args().nth(1).expect("APK path");
    let game = kite_core::Game::open(path.as_ref())
        .unwrap()
        .expect("Unsupported APK");
    let mut out = io::stdout().lock();
    for line in io::stdin().lock().lines() {
        let line = line.unwrap();
        let (mime, bytes) = match line.as_str() {
            "controls" => ("text/javascript", game.controls().as_bytes().to_vec()),
            "policy" => ("text/plain", kite_core::POLICY.as_bytes().to_vec()),
            _ => game.response(&line).unwrap_or(("missing", vec![])),
        };
        writeln!(out, "{} {}", bytes.len(), mime).unwrap();
        out.write_all(&bytes).unwrap();
        out.flush().unwrap();
    }
}
