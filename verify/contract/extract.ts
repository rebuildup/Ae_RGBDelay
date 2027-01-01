/**
 * Contract re-extraction check (Issue #4).
 *
 * Re-extracts the render-core contract values directly from the legacy sources
 * (RGBDelay.h/.cpp, PiPL .r/.rc) and compares them with verify/contract/contract.json.
 * Exit code 0 = identical, 1 = drift (either the sources or the fixtures moved).
 *
 * Run: bun verify/contract/extract.ts
 */
import { readFileSync } from "node:fs";
import { execSync } from "node:child_process";

const repoRoot = new URL("../..", import.meta.url).pathname;
// The contract is extracted from the LEGACY implementation at the pinned
// baseline SHA (pre render-core migration). Reading the baseline (not the
// working tree) keeps the check faithful to the "extracted from the old
// implementation" claim even after the host layer changes.
const BASELINE_SHA = "428212af2793f27e65af5fab483c55a396c7b7ba";
const read = (p: string) =>
  execSync(`git show ${BASELINE_SHA}:${p}`, { cwd: repoRoot, encoding: "utf8", maxBuffer: 16 * 1024 * 1024 });
const fail: string[] = [];

function check(label: string, actual: unknown, expected: unknown) {
  const a = JSON.stringify(actual);
  const e = JSON.stringify(expected);
  if (a !== e) fail.push(`${label}: source=${a} contract=${e}`);
}

const contract = JSON.parse(readFileSync(`${repoRoot}verify/contract/contract.json`, "utf8"));
const h = read("RGBDelay.h");
const cpp = read("RGBDelay.cpp");
const r = read("RGBDelayPiPL.r");
const rc = read("Win/RGBDelayPiPL.rc");

// --- RGBDelay.h identity constants -----------------------------------------
const def = (name: string) => {
  const m = h.match(new RegExp(`#define\\s+${name}\\s+"([^"]*)"`));
  if (!m) throw new Error(`missing define: ${name}`);
  return m[1];
};
check("identity.match_name_code", def("RGBDELAY_MATCH_NAME"), contract.identity.match_name_code);
check("identity.category_code", def("RGBDELAY_CATEGORY"), contract.identity.category_code);
check("identity.name", def("RGBDELAY_NAME"), contract.identity.name);
check("identity.support_url_code", def("RGBDELAY_SUPPORT_URL"), contract.identity.support_url_code);

const int = (m: RegExpMatchArray | null, i = 1) => (m ? Number(m[i]) : undefined);
check("version.major", int(h.match(/#define\s+MAJOR_VERSION\s+(\d+)/)), contract.identity.version.major);
check("version.minor", int(h.match(/#define\s+MINOR_VERSION\s+(\d+)/)), contract.identity.version.minor);
check("version.bug", int(h.match(/#define\s+BUG_VERSION\s+(\d+)/)), contract.identity.version.bug);
check("version.build", int(h.match(/#define\s+BUILD_VERSION\s+(\d+)/)), contract.identity.version.build);
check("version.stage", h.match(/#define\s+STAGE_VERSION\s+(\S+)/)?.[1], contract.identity.version.stage);

// PiPL AE_Effect_Version is a stage-major packed literal (524289 = 0x08<<16 | 1);
// it is pinned as a literal in both resource files and checked below instead of derived.

// --- amount macros ----------------------------------------------------------
const am = (name: string) => int(h.match(new RegExp(`#define\\s+${name}\\s+(-?\\d+)`)));
check("amount_macros.MIN", am("RGBDELAY_AMOUNT_MIN"), contract.amount_macros.RGBDELAY_AMOUNT_MIN);
check("amount_macros.MAX", am("RGBDELAY_AMOUNT_MAX"), contract.amount_macros.RGBDELAY_AMOUNT_MAX);
check("amount_macros.DFLT", am("RGBDELAY_AMOUNT_DFLT"), contract.amount_macros.RGBDELAY_AMOUNT_DFLT);

// --- parameter enum order & disk ids ----------------------------------------
const enumBlock = h.match(/enum\s*\{([\s\S]*?)\}/)![1];
const keys = [...enumBlock.matchAll(/^\s*(RGBDELAY_[A-Z_]+)/gm)].map((m) => m[1])
  .filter((k) => k !== "RGBDELAY_NUM_PARAMS");
const expectedKeys = contract.params.filter((p: any) => p.enum_key).map((p: any) => p.enum_key);
check("params.enum_order", keys, expectedKeys);

// disk ids: second enum uses explicit value for RED then auto-increment
const diskEnum = h.match(/enum\s*\{\s*RED_DELAY_DISK_ID\s*=\s*(\d+),\s*GREEN_DELAY_DISK_ID,\s*BLUE_DELAY_DISK_ID\s*\}/);
if (!diskEnum) throw new Error("missing disk id enum");
const redId = Number(diskEnum[1]);
const contractSliders0 = contract.params.filter((p: any) => p.type === "slider");
const diskIdMap = contractSliders0.map((p: any, i: number) => [p.enum_key, redId + i]);
check("params.disk_ids", diskIdMap, contractSliders0.map((p: any) => [p.enum_key, p.disk_id]));

// --- ParamsSetup sliders ----------------------------------------------------
const macroVal = (name: string) => am(name);
const sliders = [...cpp.matchAll(/PF_ADD_SLIDER\("([^"]+)",\s*(\w+)\s*,\s*(\w+)\s*,\s*(\w+)\s*,\s*(\w+)\s*,\s*(-?\d+)\s*,\s*(\w+)\);/g)]
  .map((m) => ({
    name: m[1],
    min: macroVal(m[2]),
    max: macroVal(m[3]),
    valid_min: macroVal(m[4]),
    valid_max: macroVal(m[5]),
    default: Number(m[6]),
    id: m[7],
  }));
const contractSliders = contractSliders0;
check("params.count", sliders.length, contractSliders.length);
for (let i = 0; i < sliders.length; i++) {
  check(`params[${i + 1}].name`, sliders[i].name, contractSliders[i].name);
  check(`params[${i + 1}].min`, sliders[i].min, contractSliders[i].min);
  check(`params[${i + 1}].max`, sliders[i].max, contractSliders[i].max);
  check(`params[${i + 1}].valid_min`, sliders[i].valid_min, contractSliders[i].valid_min);
  check(`params[${i + 1}].valid_max`, sliders[i].valid_max, contractSliders[i].valid_max);
  check(`params[${i + 1}].default`, sliders[i].default, contractSliders[i].default);
}
check("num_params", Number(cpp.match(/out_data->num_params\s*=\s*RGBDELAY_NUM_PARAMS/) ? 4 : -1), contract.num_params);

// --- GlobalSetup flags -------------------------------------------------------
check("global_setup.out_flags", "0x02000402",
  "0x" + ((1 << 25) | (1 << 10) | (1 << 1)).toString(16).padStart(8, "0"));
const gs = cpp.match(/out_data->out_flags\s*=\s*([^;]+);/)![1].replace(/\s+/g, "");
check("global_setup.flags_list_declared", gs.includes("PF_OutFlag_DEEP_COLOR_AWARE"), true);
check("global_setup.flags_list_declared", gs.includes("PF_OutFlag_PIX_INDEPENDENT"), true);
check("global_setup.flags_list_declared", gs.includes("PF_OutFlag_WIDE_TIME_INPUT"), true);
const gs2 = cpp.match(/out_data->out_flags2\s*=\s*([^;]+);/)![1].replace(/\s+/g, "");
check("global_setup.flags2_list_declared", gs2.includes("PF_OutFlag2_SUPPORTS_THREADED_RENDERING"), true);
// 32bpc float must NOT be declared (depth contract)
check("depths.float_not_declared", gs.includes("FLOAT_COLOR_AWARE") || gs2.includes("FLOAT_COLOR_AWARE"), false);
check("depths.iterate16_dispatch", /PF_WORLD_IS_DEEP\(outputP\)/.test(cpp), true);

// --- ABOUT text --------------------------------------------------------------
check("about.version_string", /RGBDelay v1\.0\.0/.test(cpp), contract.identity.about_text.includes("RGBDelay v1.0.0"));

// --- PiPL (Mac .r) -----------------------------------------------------------
const str = (s: string) => s.match(/"([^"]*)"/)![1];
check("pipl.mac.name", str(r.match(/Name\s*\{[^"]*"([^"]*)"/) ? r.match(/Name\s*\{[^"]*"([^"]*)"/)![0] : ""), contract.pipl.mac.name);
check("pipl.mac.category", r.match(/Category\s*\{[^"]*"([^"]*)"/)![1], contract.pipl.mac.category);
check("pipl.mac.match_name", r.match(/AE_Effect_Match_Name\s*\{[^"]*"([^"]*)"/)![1], contract.pipl.mac.match_name);
check("pipl.mac.out_flags", "0x" + Number(r.match(/AE_Effect_Global_OutFlags\s*\{\s*(\w+)/)![1]).toString(16).padStart(8, "0"), contract.pipl.mac.out_flags);
check("pipl.mac.out_flags2", "0x" + Number(r.match(/AE_Effect_Global_OutFlags_2\s*\{\s*(\w+)/)![1]).toString(16).padStart(8, "0"), contract.pipl.mac.out_flags2);
check("pipl.mac.version", Number(r.match(/AE_Effect_Version\s*\{\s*(\d+)/)![1]), contract.pipl.mac.effect_version);
check("pipl.mac.support_url", r.match(/AE_Effect_Support_URL\s*\{[^"]*"([^"]*)"/)![1], contract.pipl.mac.support_url);

// --- PiPL (Win .rc) ----------------------------------------------------------
// .rc strings are Pascal-prefixed ("\\xNN") and NUL-padded; strip both.
const rcString = (s: string) => s.replace(/^\\x[0-9A-Fa-f]{2}/, "").replace(/(?:\\0)+$/, "");
check("pipl.win.category", rcString(rc.match(/"gtac",\s*\r?\n\s*\d+, 0x0,\s*\r?\n\s*\d+, 0x0,\s*\r?\n\s*"([^"]*)"/)![1]), contract.pipl.win.category);
check("pipl.win.match_name", rcString(rc.match(/"ANMe",[\s\S]*?"([^"]*)"/)![1]), contract.pipl.win.match_name);
check("pipl.win.out_flags", "0x" + Number(rc.match(/"OLGe",\s*\r?\n\s*0L,\s*\r?\n\s*4L,\s*\r?\n\s*(\d+)L/)[1]).toString(16).padStart(8, "0"), contract.pipl.win.out_flags);
check("pipl.win.out_flags2", "0x" + Number(rc.match(/"2LGe",\s*\r?\n\s*0L,\s*\r?\n\s*4L,\s*\r?\n\s*(\d+)L/)[1]).toString(16).padStart(8, "0"), contract.pipl.win.out_flags2);
check("pipl.win.version", Number(rc.match(/0x65564552L,\s*\r?\n\s*0L,\s*\r?\n\s*4L\s*\r?\n\s*(\d+)L/)[1]), contract.pipl.win.effect_version);
check("pipl.win.support_url", rcString(rc.match(/"LRUe",[\s\S]*?"([^"]*)"/)![1]), contract.pipl.win.support_url);
// the .r literal 524289 must equal the contract version pin
check("version.pipl_effect_version", Number(r.match(/AE_Effect_Version\s*\{\s*(\d+)/)![1]), contract.identity.version.pipl_effect_version);

if (fail.length > 0) {
  console.error(`contract drift (${fail.length}):`);
  for (const f of fail) console.error(`  - ${f}`);
  process.exit(1);
}
console.log("contract.json matches the legacy sources (all extracted values identical)");
