/** The imports of the self-test in `tour-photos-selftest.ts`: many files at once, again, and after some tours were deleted. */
import { api } from "./api";
import { openTour, untilCore } from "./diagnostics";
import { watchImports } from "./gpx-selftest";
import { t } from "./i18n";
import { $, typeInto } from "./messages-selftest-tools";
import { allTrue, same, type Run } from "./photo-selftest-tools";
import type { TourPhotosSetup } from "./tour-photos-selftest";
import type { ToursPanel } from "./tours";

/** What the user calls the first tour. */
export const RENAMED = "Runde am See";

export const tourNamed = async (name: string) => (await api.tracksList()).find((track) => track.name === name)!.id;

export async function importSteps(run: Run, tours: ToursPanel, { gpx, late }: TourPhotosSetup): Promise<void> {
  const watch = watchImports(tours);
  /** All there is to say of all tours. */
  const everything = async () => JSON.stringify(await Promise.all((await watch.ids()).map((id) => api.trackDetail(id))));
  const known = (count: number) => t("tracks.known.many", { count });

  await run("many_files_once", async () => {
    const { last, told, asked } = await watch.take(gpx);
    const line = `${t("tracks.imported.many", { count: 11 })} · ${t("tracks.known.one")}`;
    const steps = [1, 12].map((n) => t("tracks.importing", { n, all: 12 }));
    return allTrue(
      { tours: (await watch.ids()).length === 11 && watch.rows() === 11, line: last.startsWith(line), progress: told[0] === steps[0] && told.includes(steps[1]!), asked: asked.length === 0 },
      { last, told },
    );
  });

  await run("second_import_changes_nothing", async () => {
    const id = await tourNamed("Seeweg");
    await openTour(id);
    // The name is stored when the field is left, as with Enter.
    typeInto($<HTMLInputElement>("track-name"), RENAMED);
    $("track-name").blur();
    await untilCore("the new name", async () => (await api.trackDetail(id)).record.name === RENAMED);
    const before = await everything();
    const { last, asked } = await watch.take(gpx);
    return allTrue({ same: (await everything()) === before, line: last === known(12), asked: asked.length === 0 }, { last });
  });

  await run("deleted_asked_once", async () => {
    const before = await watch.ids();
    // The file of the first one names no sport.
    const gone = await Promise.all(["Moorweg", "Talweg", "Kammweg"].map(tourNamed));
    for (const id of gone) await api.trackDelete(id);
    const question = t("tracks.deleted.confirm.many", { count: 3 });
    const no = await watch.take(gpx);
    const left = `${known(9)} · ${t("count.files.many", { count: 3 })} nicht hinzugefügt`;
    const declined = same(no.asked, [question]) && no.last.startsWith(left) && (await watch.ids()).length === 8;
    watch.say(true);
    const rows = watch.rows();
    const yes = await watch.take([...gpx, late]);
    const now = await watch.ids();
    return allTrue(
      {
        declined,
        // The new tour is listed while the user thinks, and the list was read once more at the end.
        up_to_date: same(yes.atQuestion, [t("tracks.importing", { n: 13, all: 13 }), rows + 1]) && yes.reads === 2,
        restored: same(yes.asked, [question]) && yes.last.startsWith(`${t("tracks.imported.many", { count: 4 })} · ${known(9)}`),
        same_tours: now.length === 12 && before.every((id) => now.includes(id)),
        selected: gone.includes(tours.selected()?.record.id ?? ""),
      },
      { no, yes },
    );
  });
  watch.stop();
}
