/** What of one's own can be sent: the tours (no flights), newest first, and the saved routes. */
import { api } from "./api";
import { totalKilometres } from "./format";
import { t } from "./i18n";
import type { Choice } from "./message-choose";
import { profileNames } from "./route";
import { beginOf, isFlight, type TourItem } from "./tour-filter";
import { day } from "./tours";

const facts = (parts: string[]) => parts.filter((part) => part !== "").join(" · ");

/** `titleOf` names a tour as the list of "Touren" does. */
export async function tourChoices(titleOf: (item: TourItem) => string): Promise<Choice[]> {
  const { tracks } = await api.toursOverview();
  return tracks
    .filter((record) => record.state === "finished" && !isFlight(record))
    .map((record): TourItem => ({ record, activities: [record.activity], flight: null }))
    .sort((a, b) => beginOf(b) - beginOf(a))
    .map((item) => ({
      id: item.record.id,
      title: titleOf(item),
      facts: facts([
        day(beginOf(item)),
        t(`activity.${item.record.activity}`),
        item.record.stats ? totalKilometres(item.record.stats.distance_m) : "",
      ]),
    }));
}

export async function routeChoices(): Promise<Choice[]> {
  const routes = await api.routesList();
  return routes.map((route) => ({
    id: route.id,
    title: route.name,
    facts: facts([profileNames(route.profile), totalKilometres(route.distance_m)]),
  }));
}
