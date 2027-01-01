/**
 * verify/aexlo/compare.ts (Issue #4, acceptance 2)
 *
 * Loads the OLD-sha binary and the CANDIDATE binary of the RGBDelay effect in
 * SEPARATE processes via aexlo, renders the same deterministic inputs, and
 * compares the raw outputs byte-for-byte (8/16bpc only - 32bpc is outside the
 * legacy contract).
 *
 * NOT_RUN on this Linux environment and until AE_SDK_DOWNLOAD_TOKEN is
 * restored (see README.md). The aexlo invocation command is configurable via
 * AEXLO_CMD because aexlo is under heavy development; its exact CLI shape is
 * confirmed at first CI execution.
 *
 * Exit codes: 0 = all cases OK on both binaries and outputs identical;
 * 1 = any case classified otherwise (classification JSON on stdout).
 */
import { spawnSync } from "node:child_process";
import { mkdirSync, writeFileSync, readFileSync, existsSync } from "node:fs";

interface CaseSpec {
  name: string;
  // Frame content per reference time: the driver materializes one solid-color
  // frame per distinct reference time so each channel samples a known frame.
  frames: { id: number; alpha: number; red: number; green: number; blue: number }[];
  delays: { red: number; green: number; blue: number };
  width: number;
  height: number;
}

const CASES: CaseSpec[] = [
  { name: "zero_delay", frames: [{ id: 0, alpha: 255, red: 90, green: 120, blue: 200 }], delays: { red: 0, green: 0, blue: 0 }, width: 320, height: 240 },
  { name: "same_time", frames: [{ id: 0, alpha: 255, red: 10, green: 20, blue: 30 }, { id: 1, alpha: 128, red: 200, green: 100, blue: 50 }], delays: { red: 2, green: 2, blue: 5 }, width: 320, height: 240 },
  { name: "three_times", frames: [{ id: 0, alpha: 255, red: 90, green: 120, blue: 200 }, { id: 1, alpha: 200, red: 10, green: 230, blue: 40 }, { id: 2, alpha: 90, red: 250, green: 5, blue: 60 }], delays: { red: 0, green: 3, blue: 7 }, width: 320, height: 240 },
  { name: "first_last", frames: [{ id: 0, alpha: 255, red: 1, green: 2, blue: 3 }, { id: 1, alpha: 255, red: 250, green: 251, blue: 252 }], delays: { red: -100, green: 100, blue: -100 }, width: 320, height: 240 },
  { name: "out_of_range", frames: [{ id: 0, alpha: 255, red: 90, green: 120, blue: 200 }], delays: { red: 999, green: -999, blue: 999 }, width: 320, height: 240 },
  { name: "checkout_fail_mid", frames: [], delays: { red: 0, green: 3, blue: 7 }, width: 320, height: 240 },
];

const TIMEOUT_SECONDS = Number(process.env.AEXLO_TIMEOUT_SECONDS ?? 60);

function classify(oldRes: ReturnType<typeof runOnce>, newRes: ReturnType<typeof runOnce>): { status: string; detail?: string } {
  for (const r of [oldRes, newRes]) {
    if (r.timedOut) return { status: "TIMEOUT", detail: `${r.side} exceeded ${TIMEOUT_SECONDS}s` };
    if (r.crashed) return { status: "CRASH", detail: `${r.side} signal ${r.signal}` };
    if (r.code !== 0) {
      if (/suite.*(missing|unsupported)|missing.*suite/i.test(r.output)) return { status: "SUITE_MISSING", detail: r.side };
      if (/stub/i.test(r.output)) return { status: "STUBBED", detail: r.side };
      return { status: "LOAD_ERROR", detail: `${r.side}: ${r.code}` };
    }
  }
  if (!oldRes.rawPath || !newRes.rawPath || !existsSync(oldRes.rawPath) || !existsSync(newRes.rawPath)) {
    return { status: "LOAD_ERROR", detail: "missing output dump" };
  }
  const a = readFileSync(oldRes.rawPath);
  const b = readFileSync(newRes.rawPath);
  if (a.length !== b.length) return { status: "RENDER_DIFF", detail: `size ${a.length} vs ${b.length}` };
  for (let i = 0; i < a.length; i++) {
    if (a[i] !== b[i]) {
      return { status: "RENDER_DIFF", detail: `first diff at byte ${i} (0x${a[i].toString(16)} vs 0x${b[i].toString(16)})` };
    }
  }
  return { status: "OK" };
}

function runOnce(side: "old" | "new", plugin: string, caseJsonPath: string, outDir: string, depth: 8 | 16) {
  const rawPath = `${outDir}/${side}.d${depth}.raw`;
  const cmdTemplate = process.env.AEXLO_CMD ??
    "aexlo render --plugin {plugin} --case {case} --out {out} --depth {depth}";
  const cmd = cmdTemplate
    .replaceAll("{plugin}", plugin)
    .replaceAll("{case}", caseJsonPath)
    .replaceAll("{out}", rawPath)
    .replaceAll("{depth}", String(depth));
  const parts = cmd.split(" ");
  const res = spawnSync(parts[0], parts.slice(1), {
    timeout: TIMEOUT_SECONDS * 1000,
    encoding: "buffer",
  });
  return {
    side,
    rawPath,
    timedOut: (res.error as NodeJS.ErrnoException | undefined)?.code === "ETIMEDOUT",
    crashed: res.signal !== null,
    signal: res.signal ?? undefined,
    code: res.status ?? -1,
    output: res.stdout?.toString() ?? "" + res.stderr?.toString() ?? "",
  };
}

async function main() {
  const args = process.argv.slice(2);
  const get = (flag: string) => {
    const i = args.indexOf(flag);
    return i >= 0 ? args[i + 1] : undefined;
  };
  const oldBin = get("--old") ?? "";
  const newBin = get("--new") ?? "";
  const shaOld = get("--sha-old") ?? "unknown";
  const shaNew = get("--sha-new") ?? "unknown";
  if (!oldBin || !newBin) {
    console.error("usage: compare.ts --old <plugin> --new <plugin> [--sha-old X --sha-new Y]");
    process.exit(2);
  }
  const outDir = ".tmp/aexlo-compare";
  mkdirSync(outDir, { recursive: true });

  const report: Record<string, unknown> = {
    product: "Ae_RGBDelay",
    old: { binary: oldBin, sha: shaOld },
    new: { binary: newBin, sha: shaNew },
    cases: {},
  };
  let allOk = true;
  for (const c of CASES) {
    const casePath = `${outDir}/${c.name}.json`;
    writeFileSync(casePath, JSON.stringify(c));
    for (const depth of [8, 16] as const) {
      const oldRes = runOnce("old", oldBin, casePath, outDir, depth);
      const newRes = runOnce("new", newBin, casePath, outDir, depth);
      const verdict = classify(oldRes, newRes);
      report.cases[`${c.name}.d${depth}`] = verdict;
      if (verdict.status !== "OK") allOk = false;
      console.error(`${c.name}.d${depth}: ${verdict.status} ${verdict.detail ?? ""}`);
    }
  }
  console.log(JSON.stringify(report, null, 2));
  process.exit(allOk ? 0 : 1);
}

main();
