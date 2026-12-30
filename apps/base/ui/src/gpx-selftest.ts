/** GPX files for the self-tests, and their check of importing many of them (part of `OUTDOOR_SELFTEST_TOURS`). */
import { invoke } from "@tauri-apps/api/core";
import { api } from "./api";
import { text } from "./diagnostics";
import { t } from "./i18n";
import type { ToursPanel } from "./tours";

const START = Date.UTC(2024, 6, 1, 8);

/** The hike of `fixtures/gpx/synthetic_two_segments.gpx`, begun `minutes` later. */
function hike(minutes: number, type: string): string {
  const point = (seconds: number, lat: string, lon: string, ele: string) => {
    const time = new Date(START + minutes * 60_000 + seconds * 1000).toISOString();
    return `<trkpt lat="${lat}" lon="${lon}"><ele>${ele}</ele><time>${time}</time></trkpt>`;
  };
  const first = [
    point(0, "47.4400000", "11.2500000", "920.0"),
    point(10, "47.4401000", "11.2500000", "921.5"),
    point(20, "47.4402000", "11.2500000", "923.0"),
  ];
  const second = [point(1800, "47.4402000", "11.2501000", "923.0"), point(1810, "47.4403000", "11.2501000", "924.5")];
  const segments = [first, second].map((points) => `<trkseg>${points.join("")}</trkseg>`).join("");
  return `<?xml version="1.0" encoding="UTF-8"?>
<gpx version="1.1" creator="self-test" xmlns="http://www.topografix.com/GPX/1/1"><trk><name>Seeweg ${minutes}</name>${type}${segments}</trk></gpx>`;
}

/**
 * Writes a GPX file into the data folder and returns its path. Base knows a
 * recording again, so who needs another tour takes a number not used yet.
 */
export function gpxFile(minutes: number, type = "<type>hiking</type>"): Promise<string> {
  return invoke<string>("selftest_flight_file", { name: `hike-${minutes}.gpx`, text: hike(minutes, type) });
}

/**
 * Twelve files at once: the progress, one read of the list, no tour twice, one
 * question about the deleted ones, a message from elsewhere stays, and the end
 * with another account. `true`, or what was found.
 */
export async function manyGpxFiles(panel: ToursPanel): Promise<unknown> {
  const real = { ...api };
  const answer = panel.autoConfirm;
  const asked: string[] = [];
  let yes = false;
  /** What stands there while the user is asked: the message line and how many tours are listed. */
  let atQuestion: unknown[] = [];
  const listed = () => document.querySelectorAll("#track-list li[data-id]").length;
  panel.autoConfirm = (question) => {
    asked.push(question);
    atQuestion = [text("message"), listed()];
    return yes;
  };
  const told: string[] = [];
  const observer = new MutationObserver(() => told.push(text("message")));
  observer.observe(document.getElementById("message")!, { childList: true });
  let reads = 0;
  api.toursOverview = () => (reads++, real.toursOverview());
  const all = async () => (await real.toursOverview()).tracks.map((track) => track.id).sort();
  /** Imports them; what was told and asked meanwhile, and how often the list was read. */
  const take = async (...imports: string[][]) => {
    // As the button and dropping files do. The observer hears of it after this.
    document.getElementById("message")!.textContent = "";
    await new Promise((resolve) => setTimeout(resolve));
    [told.length, asked.length, reads] = [0, 0, 0];
    await Promise.all(imports.map((files) => panel.importPaths(files)));
    // The observer is told of the last line after this.
    await new Promise((resolve) => setTimeout(resolve));
    return { last: text("message"), told: [...told], asked: [...asked], reads };
  };
  const before = await all();
  const ids = async () => (await all()).filter((id) => !before.includes(id));
  let made: string[] = [];
  try {
    // The first one names no sport.
    const files = [await gpxFile(100, "")];
    for (let i = 101; i < 112; i++) files.push(await gpxFile(i));
    const found: Record<string, unknown> = {};
    const expect = (what: string, right: boolean, seen: unknown) => {
      if (!right) found[what] = seen;
    };
    const first = await take(files);
    made = await ids();
    expect("came", made.length === 12 && first.last.startsWith(t("tracks.imported.many", { count: 12 })), first);
    const steps = [1, 12].map((n) => t("tracks.importing", { n, all: 12 }));
    expect("progress", first.told[0] === steps[0] && first.told.includes(steps[1]!), first);
    expect("read once", first.reads === 1 && first.asked.length === 0, first);
    const last = panel.selected()?.record.id;

    await panel.select(before[0]!);
    const again = await take([files[0]!], files);
    const known = t("tracks.known.one");
    expect("known", again.last === `${known} · ${t("tracks.known.many", { count: 12 })}` && (await ids()).join() === made.join(), again);
    expect("summary kept", again.told.includes(`${known} · ${t("tracks.importing", { n: 1, all: 12 })}`), again);
    expect("known selected", last !== undefined && panel.selected()?.record.id === last, [last, panel.selected()?.record.id]);

    const untyped = (await real.tracksList()).find((track) => track.name === "Seeweg 100")!.id;
    const gone = [untyped, ...made.filter((id) => id !== untyped).slice(0, 2)];
    for (const id of gone) await real.trackDelete(id);
    const question = t("tracks.deleted.confirm.many", { count: 3 });
    const no = await take(files);
    const left = `${t("tracks.known.many", { count: 9 })} · ${t("count.files.many", { count: 3 })} nicht hinzugefügt`;
    expect("declined", no.asked.join("|") === question && no.last.startsWith(left) && (await ids()).length === 9, no);
    yes = true;
    const rows = listed();
    const back = await take([...files, await gpxFile(112)]);
    const end = t("tracks.importing", { n: 13, all: 13 });
    expect("up to date while asked", atQuestion.join() === `${end},${rows + 1}` && back.reads === 2, [atQuestion, rows, back.reads]);
    made = [...made, ...(await ids()).filter((id) => !made.includes(id))].sort();
    expect("one more", made.length === 13, made);
    const restored = `${t("tracks.imported.many", { count: 4 })} · ${t("tracks.known.many", { count: 9 })}`;
    expect("restored", back.asked.join("|") === question && back.last.startsWith(restored), back);
    expect("the same tours", (await ids()).join() === made.join(), await ids());
    expect("shown", gone.includes(panel.selected()?.record.id ?? ""), panel.selected()?.record.id);

    // An error from elsewhere stays until the summary comes.
    const stranger = "Meldung von woanders";
    const line = document.getElementById("message")!;
    api.trackImportGpx = async (...file) => {
      if (file[0] === files[5]) line.textContent = stranger;
      return real.trackImportGpx(...file);
    };
    const beside = await take(files);
    const after = beside.told.slice(beside.told.indexOf(stranger));
    expect("message kept", after.join("|") === `${stranger}|${t("tracks.known.many", { count: 12 })}`, beside.told);

    // From the third file on the command is told of an account that is not open.
    const more: string[] = [];
    for (let i = 113; i < 118; i++) more.push(await gpxFile(i));
    let calls = 0;
    api.trackImportGpx = (path, activity, mode, account) => {
      calls += 1;
      return real.trackImportGpx(path, activity, mode, path === more[2] ? crypto.randomUUID() : account);
    };
    const stopped = await take(more);
    const rest = t("tours.import.stopped", { files: t("count.files.many", { count: 3 }) });
    expect("stopped", calls === 3 && stopped.last === `${t("tracks.imported.many", { count: 2 })} · ${rest}`, [calls, stopped]);
    expect("nothing came after it", (await ids()).length === 15, await ids());
    return Object.keys(found).length === 0 || found;
  } finally {
    observer.disconnect();
    Object.assign(api, real);
    panel.autoConfirm = answer;
    for (const id of await ids()) await real.trackDelete(id);
    await panel.refresh();
  }
}
