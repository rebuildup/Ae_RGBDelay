/**
 * verify/bench/aggregate.ts (Issue #4, supervision ruling: quiet-environment
 * re-measurement is the final condition for improvement claims)
 *
 * Aggregates criterion output (crates/target/criterion/<group>/<bench>/new/)
 * into a results JSON with median + p95 per bench and the rust-vs-reference
 * improvement per configuration.
 *
 * Run after `mise run bench:core` (or cargo bench --manifest-path crates/Cargo.toml):
 *   bun verify/bench/aggregate.ts --out verify/bench/results-<date>.json
 */
import { readFileSync, writeFileSync, existsSync } from "node:fs";
import { execSync } from "node:child_process";

interface Est {
  median: { point_estimate: number; confidence_interval: { lower_bound: number; upper_bound: number } };
}

function medianMs(dir: string): { median: number; ci: [number, number] } | null {
  const p = `${dir}/estimates.json`;
  if (!existsSync(p)) return null;
  const e = JSON.parse(readFileSync(p, "utf8")) as Est;
  return {
    median: e.median.point_estimate / 1e6,
    ci: [
      e.median.confidence_interval.lower_bound / 1e6,
      e.median.confidence_interval.upper_bound / 1e6,
    ],
  };
}

function p95Ms(dir: string): number | null {
  const p = `${dir}/sample.json`;
  if (!existsSync(p)) return null;
  const s = JSON.parse(readFileSync(p, "utf8")) as { iters: number[]; times: number[] };
  const perIter = s.times.map((t, i) => t / s.iters[i]).sort((a, b) => a - b);
  const n = perIter.length;
  if (n === 0) return null;
  return perIter[Math.min(n - 1, Math.round(0.95 * (n - 1)))] / 1e6;
}

function peakRssKb(): number | null {
  const i = process.argv.indexOf("--peak-rss-file");
  if (i < 0) return null;
  const log = readFileSync(process.argv[i + 1], "utf8");
  const m = log.match(/Maximum resident set size \(kbytes\): (\d+)/);
  return m ? Number(m[1]) : null;
}

function main() {
  const outIdx = process.argv.indexOf("--out");
  const out = outIdx >= 0 ? process.argv[outIdx + 1] : null;
  const base = "crates/target/criterion";
  const groups = execSync(`ls ${base}`, { encoding: "utf8" }).trim().split("\n").filter(Boolean);
  const results: Record<string, unknown> = {};
  const improvements: Record<string, unknown> = {};
  for (const g of groups) {
    for (const impl of ["rust_core", "ref_harness"]) {
      const dir = `${base}/${g}/${impl}/new`;
      const m = medianMs(dir);
      if (!m) continue;
      results[`${g}/${impl}`] = {
        median_ms: Math.round(m.median * 1000) / 1000,
        median_ci_ms: m.ci.map((v) => Math.round(v * 1000) / 1000),
        p95_ms: Math.round((p95Ms(dir) ?? 0) * 1000) / 1000,
      };
    }
    const rust = results[`${g}/rust_core`] as { median_ms: number } | undefined;
    const ref = results[`${g}/ref_harness`] as { median_ms: number } | undefined;
    if (rust && ref) {
      improvements[g] = {
        rust_median_ms: rust.median_ms,
        ref_median_ms: ref.median_ms,
        median_improvement_pct: Math.round(((ref.median_ms - rust.median_ms) / ref.median_ms) * 1000) / 10,
      };
    }
  }
  const doc = {
    product: "Ae_RGBDelay",
    issue: 4,
    generated_by: "bun verify/bench/aggregate.ts (criterion estimates + samples)",
    environment: execSync("uname -a", { encoding: "utf8" }).trim(),
    peak_rss_kb: peakRssKb(),
    results,
    improvements,
    note: "Improvement claims on the primary heavy loads require quiet-environment (CI bench job) re-measurement (ADR-0005 final condition).",
  };
  const text = JSON.stringify(doc, null, 2);
  if (out) {
    writeFileSync(out, text);
    console.error(`written: ${out}`);
  } else {
    console.log(text);
  }
}

main();
