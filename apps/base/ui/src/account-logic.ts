// What the dialogs of the accounts say about what goes with an account. Pure
// and without the DOM.

// No run-time imports, so `node --test` can load it. The page hands over its
// `t` once (`speakWith`), so the texts stay in `de.ts`.

import type { Claim } from "./api";
import type { MessageKey } from "./i18n";

type Say = (key: MessageKey, values?: Record<string, string | number>) => string;
let say: Say = (key) => key;

export function speakWith(texts: Say): void {
  say = texts;
}

const KINDS = ["tours", "routes", "flights", "gear", "modules", "folders", "persons", "calendars", "own_days", "reviews"] as const;

/** "2 Touren und 1 Flug": what a first sign-in takes over; counts of 0 are left out. */
export function claimWhat(claim: Claim): string {
  const parts = KINDS.filter((kind) => claim[kind] > 0).map((kind) =>
    say(`account.claim.${kind}.${claim[kind] === 1 ? "one" : "many"}`, { n: claim[kind] }),
  );
  const and = say("account.claim.and");
  return parts.length <= 1 ? (parts[0] ?? "") : `${parts.slice(0, -1).join(", ")}${and}${parts[parts.length - 1]}`;
}

/**
 * Whether the entries may go to the account `name`; null: the one of the
 * invitation. A single entry goes without its number, in the singular. `photos`
 * in the texts is what is told of all that does not go along.
 */
export function claimQuestion(claim: Claim, name: string | null): string {
  const total = KINDS.reduce((sum, kind) => sum + claim[kind], 0);
  const single = total === 1 ? KINDS.find((kind) => claim[kind] === 1) : undefined;
  const stays = [claim.folders > 0 ? say("account.photos_stay") : "", claim.days_unread ? say("account.claim.days_unread") : ""];
  const photos = stays.map((sentence) => sentence && ` ${sentence}`).join("");
  // Only the list that cannot be read is here.
  if (total === 0) return `${photos} ${say("account.claim.go_on")}`.trim();
  if (single) {
    const what = say(`account.claim.${single}.single`);
    return name === null
      ? say("account.claim.single.invite", { what, photos })
      : say("account.claim.single", { what, name, photos });
  }
  const what = claimWhat(claim);
  return name === null ? say("account.claim.invite", { what, photos }) : say("account.claim", { what, name, photos });
}

/** What the removal of an account does to its photo folders and named persons; empty without any. */
export function forgottenNote(folders: number, persons: number): string {
  const parts: string[] = [];
  if (folders > 0) parts.push(say(folders === 1 ? "account.remove.folders.one" : "account.remove.folders.many", { n: folders }));
  if (persons > 0) {
    const key = folders > 0 ? "account.remove.persons.too" : "account.remove.persons";
    parts.push(say(persons === 1 ? `${key}.one` : `${key}.many`, { n: persons }));
  }
  return parts.length === 0 ? "" : [...parts, say("account.photos_stay")].join(" ");
}

/** What the removal of an account deletes of its photo calendars and birthdays; empty without any. */
export function calendarsNote({ calendars, own_days, days_unread }: Pick<Claim, "calendars" | "own_days" | "days_unread">): string {
  const counted = (key: "calendars" | "own_days", n: number) => say(`account.remove.${key}.${n === 1 ? "one" : "many"}`, { n });
  const parts: string[] = [];
  if (calendars > 0) parts.push(counted("calendars", calendars));
  if (own_days > 0) parts.push(counted("own_days", own_days));
  if (days_unread) parts.push(say("account.remove.days_unread"));
  return parts.join(" ");
}

/** What the removal of an account deletes of its reviews; empty without any. */
export const reviewsNote = (n: number): string => (n === 0 ? "" : say(`account.remove.reviews.${n === 1 ? "one" : "many"}`, { n }));
