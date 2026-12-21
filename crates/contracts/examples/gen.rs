fn main() {
    let out = std::env::args().nth(1).unwrap();
    di_contracts::generate_snapshots(std::path::Path::new(&out)).unwrap();
    std::fs::write(
        format!("{out}/page.schema.json"),
        serde_json::to_string_pretty(&di_contracts::page_schema()).unwrap() + "\n",
    )
    .unwrap();
    std::fs::write(
        format!("{out}/success-envelope.schema.json"),
        serde_json::to_string_pretty(&di_contracts::success_envelope_schema()).unwrap() + "\n",
    )
    .unwrap();
}
