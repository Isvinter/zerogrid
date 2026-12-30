/**
 * GPX files for the self-tests, what they see of an import, and a check of importing
 * many files (part of `OUTDOOR_SELFTEST_TOURS`). That Base knows them again, and the
 * question about deleted tours, are in `tour-photos-selftest.ts`.
 */
import { invoke } from "@tauri-apps/api/core";
import { api } from "./api";
import { text } from "./diagnostics";
import { t } from "./i18n";
import type { ToursPanel } from "./tours";

/** What was told and asked during an import, and how often the list was read. */
interface Seen {
  /** The message line at the end, and all it said until then. */
  last: string;
  told: string[];
  asked: string[];
  reads: number;
  /** While the user was asked last: the message line, and how many tours were listed. */
  atQuestion: [string, number];
}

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

/** Watches the imports of `panel` and answers what they ask, until `stop`. */
export function watchImports(panel: ToursPanel) {
  const { toursOverview } = api;
  const answer = panel.autoConfirm;
  let yes = false;
  let seen: Seen;
  const forget = () => (seen = { last: "", told: [], asked: [], reads: 0, atQuestion: ["", 0] });
  forget();
  const rows = () => document.querySelectorAll("#track-list li[data-id]").length;
  panel.autoConfirm = (question) => {
    seen.asked.push(question);
    seen.atQuestion = [text("message"), rows()];
    return yes;
  };
  const line = document.getElementById("message")!;
  const observer = new MutationObserver(() => seen.told.push(text("message")));
  observer.observe(line, { childList: true });
  api.toursOverview = () => (seen.reads++, toursOverview());
  return {
    say: (answers: boolean) => (yes = answers),
    /** How many tours are listed. */
    rows,
    /** The ids of all tours, without a read of the list that counts. */
    ids: async () => (await toursOverview()).tracks.map((track) => track.id).sort(),
    /** Imports these files, each list as an import of its own, all begun at once. */
    take: async (...imports: string[][]): Promise<Seen> => {
      // As the button and dropping files do. The observer hears of it after this.
      line.textContent = "";
      await new Promise((resolve) => setTimeout(resolve));
      forget();
      await Promise.all(imports.map((files) => panel.importPaths(files)));
      // The observer is told of the last line after this.
      await new Promise((resolve) => setTimeout(resolve));
      return { ...seen, last: text("message") };
    },
    stop: () => {
      observer.disconnect();
      api.toursOverview = toursOverview;
      panel.autoConfirm = answer;
    },
  };
}

/**
 * Twelve files at once: the progress, one read of the list, two imports one after the
 * other, a message from elsewhere stays, and the end with another account. `true`, or
 * what was found.
 */
export async function manyGpxFiles(panel: ToursPanel): Promise<unknown> {
  const { trackImportGpx } = api;
  const watch = watchImports(panel);
  const { take } = watch;
  const before = await watch.ids();
  const ids = async () => (await watch.ids()).filter((id) => !before.includes(id));
  try {
    // The first one names no sport.
    const files = [await gpxFile(100, "")];
    for (let i = 101; i < 112; i++) files.push(await gpxFile(i));
    const found: Record<string, unknown> = {};
    const expect = (what: string, right: boolean, seen: unknown) => {
      if (!right) found[what] = seen;
    };
    const first = await take(files);
    const made = await ids();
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

    // An error from elsewhere stays until the summary comes.
    const stranger = "Meldung von woanders";
    const line = document.getElementById("message")!;
    api.trackImportGpx = async (...file) => {
      if (file[0] === files[5]) line.textContent = stranger;
      return trackImportGpx(...file);
    };
    const beside = await take(files);
    const after = beside.told.slice(beside.told.indexOf(stranger));
    expect("message kept", after.join("|") === `${stranger}|${t("tracks.known.many", { count: 12 })}`, beside.told);

    // From the third file on the command is told of an account that is not open.
    const more: string[] = [];
    for (let i = 112; i < 117; i++) more.push(await gpxFile(i));
    let calls = 0;
    api.trackImportGpx = (path, activity, mode, account) => {
      calls += 1;
      return trackImportGpx(path, activity, mode, path === more[2] ? crypto.randomUUID() : account);
    };
    const stopped = await take(more);
    const rest = t("tours.import.stopped", { files: t("count.files.many", { count: 3 }) });
    expect("stopped", calls === 3 && stopped.last === `${t("tracks.imported.many", { count: 2 })} · ${rest}`, [calls, stopped]);
    expect("nothing came after it", (await ids()).length === 14, await ids());
    return Object.keys(found).length === 0 || found;
  } finally {
    api.trackImportGpx = trackImportGpx;
    watch.stop();
    for (const id of await ids()) await api.trackDelete(id);
    await panel.refresh();
  }
}
