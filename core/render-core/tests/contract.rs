//! Contract tests: the machine-readable contract fixtures
//! (`verify/contract/contract.json`, re-extracted from the legacy sources by
//! `bun verify/contract/extract.ts`) must match the Rust constants exactly.
//! Any drift (either side) is a compatibility break for old AEPs.

use std::fs;
use std::path::Path;

use render_core::params;
use serde_json::Value;

fn contract() -> Value {
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../verify/contract/contract.json")
        .canonicalize()
        .unwrap();
    serde_json::from_str(&fs::read_to_string(p).unwrap()).unwrap()
}

#[test]
fn identity_matches_contract() {
    let c = contract();
    assert_eq!(c["identity"]["name"].as_str().unwrap(), params::NAME);
    assert_eq!(
        c["identity"]["match_name_code"].as_str().unwrap(),
        params::MATCH_NAME
    );
    assert_eq!(
        c["identity"]["category_code"].as_str().unwrap(),
        params::CATEGORY_CODE
    );
    assert_eq!(
        c["identity"]["support_url_code"].as_str().unwrap(),
        params::SUPPORT_URL
    );
    assert_eq!(
        c["identity"]["version"]["pipl_effect_version"]
            .as_i64()
            .unwrap(),
        524289,
        "contract.json pins the LEGACY baseline version (1.0.0, baseline SHA 428212af); \
         only the release PR may change it (see CHANGELOG [1.1.0])"
    );
    assert_eq!(
        params::PIPL_EFFECT_VERSION,
        557057,
        "release version 1.1.0 develop build 1 (PF_VERSION: 1<<19 | 1<<15 | 1); \
         the legacy baseline pin above stays at 524289 on purpose"
    );
    assert_eq!(
        c["pipl"]["win"]["match_name"].as_str().unwrap(),
        params::WIN_PIPL_MATCH_NAME,
        "the Windows PiPL match name (ADBE RGBDelay) is part of old-AEP compatibility"
    );
}

#[test]
fn params_match_contract() {
    let c = contract();
    let json_params = c["params"].as_array().unwrap();
    assert_eq!(json_params.len(), params::PARAM_COUNT);
    assert_eq!(
        c["num_params"].as_i64().unwrap() as usize,
        params::PARAM_COUNT
    );

    let sliders = json_params
        .iter()
        .filter(|p| p["type"].as_str() == Some("slider"))
        .collect::<Vec<_>>();
    assert_eq!(sliders.len(), params::SLIDERS.len());

    // Input layer is index 0; sliders follow in registration order.
    assert_eq!(
        json_params[0]["enum_key"].as_str().unwrap(),
        "RGBDELAY_INPUT"
    );
    for (i, (jp, sp)) in sliders.iter().zip(params::SLIDERS.iter()).enumerate() {
        assert_eq!(jp["index"].as_i64().unwrap() as usize, i + 1);
        assert_eq!(jp["name"].as_str().unwrap(), sp.name);
        assert_eq!(jp["min"].as_i64().unwrap(), sp.min);
        assert_eq!(jp["max"].as_i64().unwrap(), sp.max);
        assert_eq!(jp["valid_min"].as_i64().unwrap(), sp.valid_min);
        assert_eq!(jp["valid_max"].as_i64().unwrap(), sp.valid_max);
        assert_eq!(jp["default"].as_i64().unwrap(), sp.default);
        assert_eq!(jp["disk_id"].as_i64().unwrap(), sp.disk_id);
    }
    // The -1/-2/-3 default quirk is deliberate and pinned.
    assert!(c["amount_macros"]["note"]
        .as_str()
        .unwrap()
        .contains("ParamsSetup passes explicit defaults -1/-2/-3"));
}

#[test]
fn depths_and_flags_match_contract() {
    let c = contract();
    let depths: Vec<u8> = c["depths_bpc"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_u64().unwrap() as u8)
        .collect();
    assert_eq!(depths, params::DEPTHS_BPC);
    assert!(depths.contains(&8) && depths.contains(&16));
    assert!(
        !depths.contains(&32),
        "32bpc is outside the legacy contract"
    );
    // PiPL out-flags (Mac) must equal GlobalSetup's code flags.
    assert_eq!(
        c["pipl"]["mac"]["out_flags"].as_str().unwrap(),
        c["global_setup"]["out_flags"].as_str().unwrap()
    );
    assert_eq!(
        c["global_setup"]["out_flags"].as_str().unwrap(),
        "0x02000402"
    );
    assert_eq!(
        c["global_setup"]["out_flags2"].as_str().unwrap(),
        "0x08000000"
    );
    // The known Windows PiPL discrepancy (missing PIX_INDEPENDENT) is recorded,
    // not fixed here.
    assert_eq!(
        c["pipl"]["win"]["out_flags"].as_str().unwrap(),
        "0x02000400"
    );
}
