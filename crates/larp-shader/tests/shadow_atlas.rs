//! Constant-cost RT local shadows atlas and 64-light tile classification
//! (`Nerr/larp-nerr@913e16e`):
//! - `2620618869072a85` (`0xb65c_23c4_01d0_60aa`) raises per-tile light slots
//!   from 16 to 64 in `code.rs` and sets `Rule::LocalWaves` in `whole.rs`.
//! - `0xe6ac855a4cddb16d` and `0xeb9a057a81d18c42` convert `+0x160` atlas
//!   stores to plain visibility via `plain_copies.rs`.
//! - The 8 replaced RT local shadow shaders write plain visibility to the
//!   light passes' atlas without the broken `<< 6` class-bit encoding.

use std::path::Path;

#[test]
fn rt_local_shadows_constant_cost_path_rules_and_replacements_match() {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    let code = std::fs::read_to_string(manifest.join("src/emit/by_hash/code.rs")).unwrap();
    assert!(code.contains("0xb65c_23c4_01d0_60aa"), "64-light classification rules missing");
    assert!(code.contains("0x50dd_1599_dd20_8467"), "GI Ultra water resolve rules missing");

    let whole = std::fs::read_to_string(manifest.join("src/emit/by_hash/whole.rs")).unwrap();
    assert!(whole.contains("0x2620_6188_6907_2a85, Rule::LocalWaves"));

    let plain = std::fs::read_to_string(manifest.join("src/emit/by_hash/plain_copies.rs")).unwrap();
    assert!(plain.contains("0xe6ac855a4cddb16d"));
    assert!(plain.contains("0xeb9a057a81d18c42"));

    let replace_dir = manifest.join("../../shaders/replace");
    for shader in [
        "002e93a6cc2aa355.compute.hlsl",
        "07c93bfb77fecebb.compute.hlsl",
        "0e64f14fae060d04.compute.hlsl",
        "559d9f0184e15fe3.compute.hlsl",
        "96ccb14ef981fd85.compute.hlsl",
        "b1eb5db361c10621.compute.hlsl",
        "c07823591d4c66c0.compute.hlsl",
        "dbdbf36298727135.compute.hlsl",
    ] {
        let src = std::fs::read_to_string(replace_dir.join(shader))
            .unwrap_or_else(|e| panic!("failed to read {shader}: {e}"));
        assert!(
            !src.contains("round(63 sqrt(v)) << 2"),
            "{shader} still carries the old #2806 atlas layout header"
        );
    }
}
