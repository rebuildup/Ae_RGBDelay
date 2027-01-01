//! RGBDelay render core (Issue #4).
//!
//! AE-independent pixel-composition library extracted from the legacy
//! `RGBDelay.cpp` kernel (`RGBDelayIterateT`). Output compatibility with the
//! legacy binary is pinned by:
//!   - the contract fixtures (`verify/contract/contract.json`, tests/contract.rs)
//!   - the golden fixtures generated from the unmodified legacy kernel
//!     (`verify/golden/cases/`, tests/golden.rs; byte-for-byte equality)
//!
//! The core owns: per-channel offset computation (`safe_sub` semantics), the
//! same-source fast path, and per-pixel channel composition (zero pixel out of
//! bounds, per-channel RGB, max alpha). Time resolution (`safe_time_calc`) and
//! `PF_CHECKOUT_PARAM` lifetime stay in the C++ host layer
//! (docs/spec/render-core-contract.md §5).

pub mod kernel;
pub mod params;

pub use kernel::{compose, depth_from_bpc, CoreError, Depth, Params, SourceDesc};
