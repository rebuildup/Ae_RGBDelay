/**
 * verify/ae-a8n/run.ts (Issue #4, acceptance 2 - real-AE procedure script)
 *
 * Drives a REAL After Effects host via ae-a8n (ido-bata/ae-a8n, Node library)
 * and checks the pinned legacy contract on a COPY of an old-version project.
 * User projects are never modified.
 *
 * STATUS: NOT_RUN on this environment (no AE host; ADR-0003). The ae-a8n API
 * surface is under development: every `a8n.*` call below carries a TODO to
 * confirm at first execution against the pinned ae-a8n version.
 */
import { cpSync, mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

// TODO(ae-a8n-api): pin and import the ae-a8n package at first execution.
// import { AeSession } from "ae-a8n";

interface Result {
  step: string;
  status: "OK" | "PARAM_MISMATCH" | "RENDER_MISMATCH" | "LOAD_ERROR" | "CRASH_HOST" | "SKIPPED";
  detail?: string;
}

const EXPECTED_DEFAULTS = { red: -1, green: -2, blue: -3 }; // ParamsSetup quirk (not AMOUNT_DFLT=0)

async function main() {
  const args = process.argv.slice(2);
  const projectPath = args[0];
  const candidatePluginDir = args[1];
  if (!projectPath || !candidatePluginDir) {
    console.error("usage: run.ts <project.aep> <candidate-plugin-dir>");
    process.exit(2);
  }

  // Isolated copy: user projects are never modified.
  const workDir = mkdtempSync(join(tmpdir(), "rgbdelay-aea8n-"));
  const projectCopy = join(workDir, "project-copy.aep");
  cpSync(projectPath, projectCopy);

  const results: Result[] = [];
  const record = (step: string, status: Result["status"], detail?: string) => {
    results.push({ step, status, detail });
    console.error(`${step}: ${status} ${detail ?? ""}`);
  };

  // TODO(ae-a8n-api): launch the isolated AE host with the candidate plugin
  // installed (and the old-sha plugin where a side-by-side install is needed).
  // const session = await AeSession.launch({ pluginDir: candidatePluginDir });
  // TODO(ae-a8n-api): open the project copy.
  // await session.openProject(projectCopy);

  // Step 2: parameter readback (old-AEP compatibility: disk IDs 1/2/3, defaults).
  // TODO(ae-a8n-api): const fx = await session.findEffect("361do_RGBDelay");
  // TODO(ae-a8n-api): const red = await fx.getParam(1); // disk id 1
  //   -> expected EXPECTED_DEFAULTS.red, etc.
  record("param-readback", "SKIPPED", "ae-a8n API pinned at first real-host run");

  // Steps 3-5: zero delay / same time / three times, verifying per-channel
  // reference frame numbers FROM PIXELS (colored, time-variant source).
  // TODO(ae-a8n-api): render frame at t, sample pixels, assert per-channel
  // source frames (red from t, green from t-3, blue from t-7 for step 5).

  // Step 9: max-alpha composition on semi-transparent sources.
  // Step 12: readback equivalence old vs candidate on the same project copy.

  console.log(JSON.stringify({ results, expectedDefaults: EXPECTED_DEFAULTS, workDir }, null, 2));
  process.exit(results.some((r) => r.status !== "OK" && r.status !== "SKIPPED") ? 1 : 0);
}

main();
