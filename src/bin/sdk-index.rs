#[path = "../sdk/catalog.rs"]
mod catalog;

fn main() {
    let args: Vec<_> = std::env::args().collect();
    assert_eq!(args.len(), 2, "usage: sdk-index /path/to/lib.wx.api.d.ts");
    let source = std::fs::read_to_string(&args[1]).expect("read official declarations");
    let entries = catalog::parse(&source, None);
    assert!(
        entries.len() > 400,
        "upstream declaration format changed: {} entries",
        entries.len()
    );
    println!(
        "{}",
        serde_json::to_string(&entries).expect("encode official API index")
    );
}
