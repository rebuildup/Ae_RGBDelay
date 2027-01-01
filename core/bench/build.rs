// Compiles the legacy reference harness (ref/harness/harness.cpp, which pulls
// the verbatim legacy kernel) at -O2 so benches compare the Rust core against
// the reference on equal optimization footing (SUPERVISION.md 5.4).
fn main() {
    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    let repo_root = std::path::Path::new(&manifest_dir)
        .join("../..")
        .canonicalize()
        .expect("repo root");
    let harness = repo_root.join("ref/harness/harness.cpp");
    let kernel = repo_root.join("ref/kernel/rgbdelay_kernel.inc");
    let stub = repo_root.join("ref/ae_stub/ae_stub.h");
    if !harness.exists() {
        panic!("legacy reference harness not found: {}", harness.display());
    }
    cc::Build::new()
        .opt_level(2)
        // Pin FP contraction off, matching ref/Makefile: the reference
        // contract is non-contracted arithmetic (GCC defaults differ per
        // platform). RGBDelay's kernel is integer-only, so this changes
        // nothing here; it keeps the bench reference identical to the golden
        // harness build (verify.yml wording relies on this).
        .flag("-ffp-contract=off")
        .flag("-std=c++17")
        .cpp(true)
        .include(repo_root.join("ref/ae_stub"))
        .define("RGBDELAY_REF_LIB_ONLY", None)
        .file(&harness)
        .compile("rgbdelay_ref");
    println!("cargo:rerun-if-changed={}", harness.display());
    println!("cargo:rerun-if-changed={}", kernel.display());
    println!("cargo:rerun-if-changed={}", stub.display());
}
