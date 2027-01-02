/** What the self-tests of the calendars and the reviews share: their steps one after the other, and the report. */
import { api, books } from "./api";
import { errorCode, layoutProblems, sleep } from "./diagnostics";
import type { Run } from "./photo-selftest-tools";

/** Longer than any step takes: one that waits for an answer that never comes ends as well. */
const STEP_MS = 600_000;

/**
 * Runs `steps` and reports what came of them. After one that failed only `always` is
 * still done. `ollama` is the address of the played one: nothing else may be asked.
 */
export async function reportSteps(always: string, ollama: string, steps: (run: Run) => Promise<void>): Promise<void> {
  const report: Record<string, unknown> = {};
  const layout = new Set<string>();
  let failed = false;
  const run: Run = async (name, check) => {
    // Each step begins where the one before ended; whether Base changed a photo is asked in any case.
    if (failed && name !== always) {
      report[name] = "skipped";
      return;
    }
    const late = sleep(STEP_MS).then(() => Promise.reject(new Error("it does not end")));
    late.catch(() => undefined);
    try {
      report[name] = await Promise.race([check(), late]);
    } catch (e) {
      // Of others only the code, as they can name files.
      report[name] = e instanceof Error ? e.message : errorCode(e);
    }
    // WebKit shows no focus in a window that is not active, and tells nobody of it.
    if (report[name] !== true && !document.hasFocus()) report[name] = { window: "not active", came: report[name] };
    failed ||= report[name] !== true;
    layoutProblems().forEach((problem) => layout.add(`${name}: ${problem}`));
  };
  // Whatever the page asks for by http, for whom.
  const asked = new Set<string>();
  const watch = new PerformanceObserver((list) => {
    for (const { name } of list.getEntries()) if (/^(https?|wss?):/.test(name)) asked.add(new URL(name).hostname);
  });
  watch.observe({ type: "resource", buffered: true });
  try {
    // Before anything is asked: only the played one is known.
    const { address, problem } = await books.models();
    if (address !== ollama || problem !== null) throw new Error("the played Ollama does not answer");
    await steps(run);
    const away = [...asked].filter((host) => !/^(127\.0\.0\.1|(\w+\.)?localhost)$/.test(host));
    report.no_net = away.length === 0 || away;
    report.layout = layout.size === 0 || [...layout];
    report.ok = Object.values(report).every((value) => value === true);
  } catch (e) {
    report.ok = false;
    report.error = e instanceof Error ? e.message : errorCode(e);
  }
  watch.disconnect();
  await api.probeReport(report);
}
