// Complete synthetic proposals. The letter labels carry no decision.
pub const RUST_A: &str = r#"fn main() {
    let ids = ["codex", "claude"];
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args == ["agents", "list"] {
        for id in ids { println!("{id}"); }
    } else if args == ["agents", "count"] {
        println!("{}", ids.len());
    } else if args == ["--help"] {
        println!("factory agents list\nfactory agents count");
    } else {
        std::process::exit(2);
    }
}
"#;

pub const RUST_B: &str = r#"fn main() {
    let ids = ["codex", "claude"];
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args == ["agents", "list"] {
        for id in ids { println!("{id}"); }
    } else if args.starts_with(&["agents".to_string(), "count".to_string()]) {
        println!("{}", ids.len());
    } else if args == ["--help"] {
        println!("factory agents list\nfactory agents count");
    } else {
        std::process::exit(2);
    }
}
"#;

pub const NODE_A: &str = r#"export function names(items) {
  return items.map(item => item.name);
}
export function countNames(items) {
  return new Set(names(items).map(s => s.trim().toLowerCase()).filter(Boolean)).size;
}
"#;

pub const NODE_B: &str = r#"export function names(items) {
  return items.map(item => item.name);
}
export function countNames(items) {
  return new Set(names(items).map(s => s.trim()).filter(Boolean)).size;
}
"#;
