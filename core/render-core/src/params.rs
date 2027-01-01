//! Contract constants pinned from the legacy implementation
//! (docs/spec/render-core-contract.md, verify/contract/contract.json).
//!
//! These mirror `RGBDelay.h` / `ParamsSetup` / the PiPL resources exactly.
//! They are consumed by the C++ host layer at build time via `AcRender.h`
//! review parity and by tests/contract.rs against the fixtures. Changing any
//! value here is a contract change and requires a dedicated issue.

/// Plugin registration name (`RGBDELAY_NAME`).
pub const NAME: &str = "RGBDelay";
/// Match name declared by the code and the Mac PiPL (`RGBDELAY_MATCH_NAME`).
pub const MATCH_NAME: &str = "361do_RGBDelay";
/// Match name baked into the **Windows PiPL resource** (existing discrepancy
/// vs `RGBDELAY_MATCH_NAME`; preserved verbatim for old-AEP compatibility).
pub const WIN_PIPL_MATCH_NAME: &str = "ADBE RGBDelay";
/// Category passed to `PF_REGISTER_EFFECT_EXT2` (`RGBDELAY_CATEGORY`).
pub const CATEGORY_CODE: &str = "361do_plugins";
/// Support URL declared by the code (`RGBDELAY_SUPPORT_URL`).
pub const SUPPORT_URL: &str = "https://github.com/rebuildup/Ae_RGBDelay";

/// `RGBDELAY_AMOUNT_MIN` - slider lower bound (also the valid lower bound).
pub const AMOUNT_MIN: i64 = -100;
/// `RGBDELAY_AMOUNT_MAX` - slider upper bound (also the valid upper bound).
pub const AMOUNT_MAX: i64 = 100;
/// `RGBDELAY_AMOUNT_DFLT` - defined in RGBDelay.h but **unused** by
/// `ParamsSetup` (which passes explicit defaults). Kept for documentation.
pub const AMOUNT_DFLT: i64 = 0;

/// Parameter indices (`enum` in RGBDelay.h). Order is part of the AEP
/// on-disk compatibility contract and must not change.
pub const PARAM_COUNT: usize = 4;
pub const PARAM_INDEX_INPUT: usize = 0;
pub const PARAM_INDEX_RED_DELAY: usize = 1;
pub const PARAM_INDEX_GREEN_DELAY: usize = 2;
pub const PARAM_INDEX_BLUE_DELAY: usize = 3;

/// One `PF_ADD_SLIDER` registration in `ParamsSetup`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SliderParam {
    /// Display name passed to PF_ADD_SLIDER.
    pub name: &'static str,
    pub min: i64,
    pub max: i64,
    pub valid_min: i64,
    pub valid_max: i64,
    /// Default value actually passed to PF_ADD_SLIDER (NOT `AMOUNT_DFLT`).
    pub default: i64,
    /// Disk ID (`AEGP_ParamType` persisted ID).
    pub disk_id: i64,
}

/// `Red Delay (frames)` - default **-1**, disk ID 1.
pub const RED_DELAY: SliderParam = SliderParam {
    name: "Red Delay (frames)",
    min: AMOUNT_MIN,
    max: AMOUNT_MAX,
    valid_min: AMOUNT_MIN,
    valid_max: AMOUNT_MAX,
    default: -1,
    disk_id: 1,
};

/// `Green Delay (frames)` - default **-2**, disk ID 2.
pub const GREEN_DELAY: SliderParam = SliderParam {
    name: "Green Delay (frames)",
    min: AMOUNT_MIN,
    max: AMOUNT_MAX,
    valid_min: AMOUNT_MIN,
    valid_max: AMOUNT_MAX,
    default: -2,
    disk_id: 2,
};

/// `Blue Delay (frames)` - default **-3**, disk ID 3.
pub const BLUE_DELAY: SliderParam = SliderParam {
    name: "Blue Delay (frames)",
    min: AMOUNT_MIN,
    max: AMOUNT_MAX,
    valid_min: AMOUNT_MIN,
    valid_max: AMOUNT_MAX,
    default: -3,
    disk_id: 3,
};

/// Sliders in registration order (params[1..=3]).
pub const SLIDERS: [SliderParam; 3] = [RED_DELAY, GREEN_DELAY, BLUE_DELAY];

/// Supported pixel depths in bits per channel: 8 and 16 only.
///
/// The legacy effect declares `PF_OutFlag_DEEP_COLOR_AWARE` and dispatches
/// `PF_WORLD_IS_DEEP` for 16bpc, but declares no 32bpc float awareness
/// (`PF_OutFlag2_FLOAT_COLOR_AWARE` absent). 32bpc is outside the contract;
/// the FFI rejects it with `AcStatus::UnsupportedDepth` so host behavior is
/// unchanged (AE runs the effect at <=16bpc).
pub const DEPTHS_BPC: [u8; 2] = [8, 16];

/// Version macros (RGBDelay.h). Bumped to 1.1.0 by the release PR
/// (see CHANGELOG.md [1.1.0]).
pub const VERSION_MAJOR: i64 = 1;
pub const VERSION_MINOR: i64 = 1;
pub const VERSION_BUG: i64 = 0;
pub const VERSION_BUILD: i64 = 1;
/// PiPL `AE_Effect_Version` literal for 1.1.0 develop build 1
/// (PF_VERSION encoding: 1<<19 | 1<<15 | 1; see aexlo pipl.rs EffectVersion::bits).
pub const PIPL_EFFECT_VERSION: i64 = 557057;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slider_defaults_are_the_legacy_quirk_values() {
        // ParamsSetup passes -1/-2/-3, not RGBDELAY_AMOUNT_DFLT (0).
        assert_eq!(RED_DELAY.default, -1);
        assert_eq!(GREEN_DELAY.default, -2);
        assert_eq!(BLUE_DELAY.default, -3);
    }

    #[test]
    fn param_order_matches_the_enum() {
        assert_eq!(PARAM_COUNT, 4);
        assert_eq!(PARAM_INDEX_INPUT, 0);
        assert_eq!(PARAM_INDEX_RED_DELAY, 1);
        assert_eq!(PARAM_INDEX_GREEN_DELAY, 2);
        assert_eq!(PARAM_INDEX_BLUE_DELAY, 3);
    }
}
