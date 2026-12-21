# Contracts directory

`schemas/` contains Draft 2020-12 protocol snapshots for the canonical DTO inventory. Implement Rust DTOs under `crates/contracts` using `serde` and `schemars`; run generator and compare snapshots before release. A schema file here is a target contract, not evidence that corresponding Rust code already exists.

Run the validation script at `docs/design-intelligence-workbench/scripts/validate_specs.py` (from the `penpot-afflatus/` workspace root) to check syntax, meta-schema, examples and relative `$ref` resolution. Keep transport DTO separate from domain aggregate and SQL row.
