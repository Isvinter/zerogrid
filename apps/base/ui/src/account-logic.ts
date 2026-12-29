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

const KINDS = ["tours", "routes", "flights", "gear", "modules", "folders", "persons"] as const;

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
 * invitation. A single entry goes without its number, in the singular.
 */
export function claimQuestion(claim: Claim, name: string | null): string {
  const total = KINDS.reduce((sum, kind) => sum + claim[kind], 0);
  const single = total === 1 ? KINDS.find((kind) => claim[kind] === 1) : undefined;
  const photos = claim.folders > 0 ? ` ${say("account.photos_stay")}` : "";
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
