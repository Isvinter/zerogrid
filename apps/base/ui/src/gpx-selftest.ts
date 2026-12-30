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
 * question about the deleted ones. `true`, or what was found.
 */
export async function manyGpxFiles(panel: ToursPanel): Promise<unknown> {
  const real = { ...api };
  const answer = panel.autoConfirm;
  const asked: string[] = [];
  let yes = false;
  panel.autoConfirm = (question) => (asked.push(question), yes);
  const told: string[] = [];
  const line = new MutationObserver(() => told.push(text("message")));
  line.observe(document.getElementById("message")!, { childList: true });
  let reads = 0;
  api.toursOverview = () => (reads++, real.toursOverview());
  const all = async () => (await real.toursOverview()).tracks.map((track) => track.id).sort();
  /** Imports them; what was told and asked meanwhile, and how often the list was read. */
  const take = async (...imports: string[][]) => {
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
    expect("progress", first.told[0] === t("tracks.importing", { n: 1, all: 12 }), first);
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
    const back = await take(files);
    const restored = `${t("tracks.imported.many", { count: 3 })} · ${t("tracks.known.many", { count: 9 })}`;
    expect("restored", back.asked.join("|") === question && back.last.startsWith(restored), back);
    expect("the same tours", (await ids()).join() === made.join(), await ids());
    expect("shown", gone.includes(panel.selected()?.record.id ?? ""), panel.selected()?.record.id);
    return Object.keys(found).length === 0 || found;
  } finally {
    line.disconnect();
    Object.assign(api, real);
    panel.autoConfirm = answer;
    for (const id of await ids()) await real.trackDelete(id);
    await panel.refresh();
  }
}
