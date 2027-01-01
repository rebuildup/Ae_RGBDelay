//! RGBDelay aexlo comparison driver (Issue #4, acceptance 2).
//!
//! Loads the OLD-sha binary and the CANDIDATE binary of the effect in
//! SEPARATE PROCESSES through aexlo (pinned =0.4.0), renders identical
//! deterministic inputs, and compares the raw outputs byte-for-byte at the
//! native depth (8/16bpc; 32bpc is outside the legacy contract).
//!
//! Implementation follows the aexlo examples/sdk_noise pattern:
//! `Host::get().load` -> `set_render_size` -> `set_input_layer` ->
//! `render_frame` -> `read_output::<D>`.
//!
//! STATUS: execution is win x64 / mac arm64 only and requires real SDK-built
//! plugin binaries -> NOT_RUN until AE_SDK_DOWNLOAD_TOKEN is restored
//! (ADR-0003). `cargo check --locked` runs on ubuntu CI (core.yml) so the
//! driver is compile-verified from now on.
//!
//! Usage:
//!   rgbdelay-aexlo-driver render --plugin <p> --case <name> --depth 8|16 --out <file>
//!   rgbdelay-aexlo-driver compare --old <p> --new <p> [--sha-old X --sha-new Y] [--workdir <dir>]

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use aexlo::{Depth16, Depth8, Host, Layer, ParamValue, Pixel, PixelDepthKind};

const WIDTH: u32 = 320;
const HEIGHT: u32 = 240;
const TIMEOUT: Duration = Duration::from_secs(60);

/// (name, (red_delay, green_delay, blue_delay)) - Issue #4 specific
/// conditions. Slider parameter indices follow the pinned contract:
/// 1 = Red Delay (frames), 2 = Green, 3 = Blue; defaults -1/-2/-3 are NOT
/// exercised here (compare mode wants deterministic explicit values).
const CASES: &[(&str, (i32, i32, i32))] = &[
    ("zero_delay", (0, 0, 0)),
    ("same_time", (2, 2, 5)),
    ("three_times", (0, 3, 7)),
    ("first_last", (-100, 100, -100)),
];

fn case_by_name(name: &str) -> Option<(i32, i32, i32)> {
    CASES
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, d)| *d)
}

/// Deterministic input pattern, channel-discriminating (a channel swap or an
/// alpha-sum bug changes the output). alpha lattice: 0 / max on a sparse grid.
fn pattern_argb8(x: u32, y: u32) -> [u8; 4] {
    let alpha = if x % 7 == 3 && y % 5 == 1 {
        0
    } else if x % 7 == 5 && y % 5 == 2 {
        255
    } else {
        ((x as u16 * 31 + y as u16 * 17) % 256) as u8
    };
    [
        alpha,
        (x % 251) as u8,
        (y % 241) as u8,
        ((x + y) % 251) as u8,
    ]
}

fn pattern_argb16(x: u32, y: u32) -> [u16; 4] {
    let alpha = if x % 7 == 3 && y % 5 == 1 {
        0
    } else if x % 7 == 5 && y % 5 == 2 {
        32768
    } else {
        ((x * 131 + y * 77) % 32769) as u16
    };
    [
        alpha,
        ((x * 101) % 32769) as u16,
        ((y * 103) % 32769) as u16,
        ((x * 107 + y) % 32769) as u16,
    ]
}

fn render_one(plugin: &Path, delays: (i32, i32, i32), depth: u8) -> Result<Vec<u8>, String> {
    let mut instance = Host::get()
        .load(plugin)
        .map_err(|e| format!("load failed: {e}"))?;

    // Contract check inside the driver: the parameter names are part of the
    // pinned contract (verify/contract/contract.json).
    for (index, expected) in [
        (1usize, "Red Delay (frames)"),
        (2, "Green Delay (frames)"),
        (3, "Blue Delay (frames)"),
    ] {
        let name = instance
            .param_name(index)
            .ok_or_else(|| format!("param {index} missing"))?;
        if name != expected {
            return Err(format!(
                "CONTRACT_MISMATCH: param {index} name is {name:?}, expected {expected:?}"
            ));
        }
    }

    instance.set_render_size(WIDTH, HEIGHT);
    match depth {
        8 => {
            instance.set_input_layer(Layer::<Depth8>::from_fn(WIDTH, HEIGHT, |x, y| {
                Pixel::from_argb(pattern_argb8(x, y))
            }));
        }
        16 => {
            if !instance.supports_depth(PixelDepthKind::U16) {
                return Err("plugin does not declare DEEP_COLOR_AWARE (16bpc)".into());
            }
            instance.set_input_layer(Layer::<Depth16>::from_fn(WIDTH, HEIGHT, |x, y| {
                Pixel::from_argb(pattern_argb16(x, y))
            }));
        }
        _ => return Err(format!("depth {depth} is outside the legacy contract (8/16 only)")),
    }

    instance
        .set_param(1, ParamValue::Slider(delays.0))
        .map_err(|e| format!("set_param red: {e}"))?;
    instance
        .set_param(2, ParamValue::Slider(delays.1))
        .map_err(|e| format!("set_param green: {e}"))?;
    instance
        .set_param(3, ParamValue::Slider(delays.2))
        .map_err(|e| format!("set_param blue: {e}"))?;

    instance.render_frame().map_err(|e| format!("render_frame: {e}"))?;

    match depth {
        8 => {
            let out = instance
                .read_output::<Depth8>()
                .map_err(|e| format!("read_output: {e}"))?;
            // AE-native ARGB byte order, no swizzle (contract doc 6).
            Ok(out
                .pixels()
                .iter()
                .flat_map(|p| [p.alpha, p.red, p.green, p.blue])
                .collect())
        }
        _ => {
            let out = instance
                .read_output::<Depth16>()
                .map_err(|e| format!("read_output: {e}"))?;
            Ok(out
                .pixels()
                .iter()
                .flat_map(|p| {
                    [p.alpha, p.red, p.green, p.blue]
                        .into_iter()
                        .flat_map(u16::to_ne_bytes)
                })
                .collect())
        }
    }
}

#[derive(Debug)]
// Variant payloads are reported through Debug in the compare-mode JSON
// detail; they are deliberately not destructured elsewhere.
#[allow(dead_code)]
enum Verdict {
    Ok,
    LoadError(String),
    SuiteMissing(String),
    Stubbed(String),
    Timeout,
    Crash(i32),
    RenderDiff { first: usize, diff_bytes: usize, len: (usize, usize) },
}

impl Verdict {
    fn name(&self) -> &'static str {
        match self {
            Verdict::Ok => "OK",
            Verdict::LoadError(_) => "LOAD_ERROR",
            Verdict::SuiteMissing(_) => "SUITE_MISSING",
            Verdict::Stubbed(_) => "STUBBED",
            Verdict::Timeout => "TIMEOUT",
            Verdict::Crash(_) => "CRASH",
            Verdict::RenderDiff { .. } => "RENDER_DIFF",
        }
    }
}

/// Runs the driver binary (this executable) once in a separate process and
/// classifies failures (SUPERVISION.md 5.5 taxonomy).
fn run_once(exe: &Path, plugin: &Path, case: &str, depth: u8, out: &Path) -> Result<Vec<u8>, Verdict> {
    let mut child = Command::new(exe)
        .arg("render")
        .arg("--plugin")
        .arg(plugin)
        .arg("--case")
        .arg(case)
        .arg("--depth")
        .arg(depth.to_string())
        .arg("--out")
        .arg(out)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| Verdict::LoadError(format!("spawn: {e}")))?;
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let stderr = child
                    .stderr
                    .take()
                    .map(|mut s| {
                        use std::io::Read;
                        let mut buf = String::new();
                        let _ = s.read_to_string(&mut buf);
                        buf
                    })
                    .unwrap_or_default();
                if !status.success() {
                    // Portable crash detection: code() is None exactly when
                    // the child was terminated by a signal (unix).
                    if status.code().is_none() {
                        return Err(Verdict::Crash(-1));
                    }
                    let lower = stderr.to_lowercase();
                    if lower.contains("suite") && (lower.contains("missing") || lower.contains("unavailable")) {
                        return Err(Verdict::SuiteMissing(stderr.trim().to_string()));
                    }
                    if lower.contains("stub") {
                        return Err(Verdict::Stubbed(stderr.trim().to_string()));
                    }
                    return Err(Verdict::LoadError(stderr.trim().to_string()));
                }
                return std::fs::read(out).map_err(|e| Verdict::LoadError(format!("read output: {e}")));
            }
            Ok(None) => {
                if start.elapsed() > TIMEOUT {
                    let _ = child.kill();
                    return Err(Verdict::Timeout);
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(e) => return Err(Verdict::LoadError(format!("wait: {e}"))),
        }
    }
}

fn compare(old: &Path, new: &Path, sha_old: &str, sha_new: &str, workdir: &Path) -> i32 {
    std::fs::create_dir_all(workdir).ok();
    let exe = std::env::current_exe().expect("current exe");
    let mut all_ok = true;
    let mut report = format!(
        "{{\n  \"old\": {{\"binary\": {:?}, \"sha\": {:?}}},\n  \"new\": {{\"binary\": {:?}, \"sha\": {:?}}},\n  \"aexlo\": \"=0.4.0\",\n  \"cases\": {{\n",
        old.display().to_string(),
        sha_old,
        new.display().to_string(),
        sha_new
    );
    for (case, delays) in CASES {
        for depth in [8u8, 16u8] {
            let key = format!("{case}.d{depth}");
            let old_out = workdir.join(format!("{key}.old.raw"));
            let new_out = workdir.join(format!("{key}.new.raw"));
            let verdict = match (
                run_once(&exe, old, case, depth, &old_out),
                run_once(&exe, new, case, depth, &new_out),
            ) {
                (Err(v), _) | (_, Err(v)) => Err(v),
                (Ok(a), Ok(b)) => {
                    if a == b {
                        Ok(())
                    } else {
                        let first = a
                            .iter()
                            .zip(b.iter())
                            .position(|(x, y)| x != y)
                            .unwrap_or(a.len().min(b.len()));
                        Err(Verdict::RenderDiff {
                            first,
                            diff_bytes: a.iter().zip(b.iter()).filter(|(x, y)| x != y).count(),
                            len: (a.len(), b.len()),
                        })
                    }
                }
            };
            let (status, detail) = match &verdict {
                Ok(()) => ("OK".to_string(), String::new()),
                Err(v) => {
                    all_ok = false;
                    (v.name().to_string(), match v {
                        Verdict::RenderDiff { first, diff_bytes, len } =>
                            format!("first diff at byte {first}, {diff_bytes} differing bytes, lengths {:?}", len),
                        other => format!("{other:?}"),
                    })
                }
            };
            eprintln!("{key}: {status} {detail} (delays={delays:?})");
            report.push_str(&format!(
                "    {:?}: {{\"status\": {:?}, \"detail\": {:?}}},\n",
                key, status, detail
            ));
        }
    }
    report.push_str("  }\n}\n");
    print!("{report}");
    if all_ok {
        0
    } else {
        1
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let get = |flag: &str| -> Option<String> {
        args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1).cloned())
    };
    let mode = args.get(1).map(|s| s.as_str()).unwrap_or("");
    match mode {
        "render" => {
            let plugin = get("--plugin").expect("--plugin required");
            let case = get("--case").expect("--case required");
            let depth: u8 = get("--depth").expect("--depth required").parse().expect("depth 8|16");
            let out = get("--out").expect("--out required");
            let delays = case_by_name(&case).unwrap_or_else(|| panic!("unknown case {case:?}"));
            match render_one(Path::new(&plugin), delays, depth) {
                Ok(bytes) => {
                    std::fs::write(&out, bytes).expect("write output");
                }
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(3);
                }
            }
        }
        "compare" => {
            let old = get("--old").expect("--old required");
            let new = get("--new").expect("--new required");
            let sha_old = get("--sha-old").unwrap_or_else(|| "unknown".into());
            let sha_new = get("--sha-new").unwrap_or_else(|| "unknown".into());
            let workdir = get("--workdir")
                .map(PathBuf::from)
                .unwrap_or_else(|| std::env::temp_dir().join("rgbdelay-aexlo-compare"));
            let code = compare(Path::new(&old), Path::new(&new), &sha_old, &sha_new, &workdir);
            std::process::exit(code);
        }
        _ => {
            eprintln!("usage: rgbdelay-aexlo-driver <render|compare> [options] (see module docs)");
            std::process::exit(2);
        }
    }
}
