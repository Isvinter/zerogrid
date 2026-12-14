/**
 * The live positions of others on the map: `LiveMap` draws those of
 * `LivePeople` (`live-people.ts`) as dots with a small menu and shows one
 * person in place of the conversation. Places never go to the log.
 */
import { closeMenu, menuAt, openMenu, placeMenuAgain } from "./action-bar";
import type { LatLon, LivePosition } from "./api";
import { currentLocale, t } from "./i18n";
import { ATTACHMENT_ICONS } from "./icons";
import { ageText, stale } from "./live-logic";
import type { MapView } from "./map";
import { el } from "./message-attachment";
import { leaveOnEscape } from "./message-preview";
import { initial } from "./messages-logic";

const $ = <T extends HTMLElement>(id: string): T => document.getElementById(id) as T;

// --- words -----------------------------------------------------------------------

const nameOf = (person: LivePosition) => person.name.trim() || t("messages.unknown");

/** "bis 15:30"; without an end "bis zum Ausschalten". */
export function untilText(ms: number | null): string {
  if (ms === null) return t("live.untilStopped");
  return t("live.until", { time: new Date(ms).toLocaleTimeString(currentLocale(), { hour: "2-digit", minute: "2-digit" }) });
}

/** "Kim · vor 2 min" and below it "± 12 m · bis 15:30". */
function personLines(person: LivePosition, now: number): { title: string; facts: string } {
  const { accuracy_m, at_ms, until_ms } = person;
  const accuracy = accuracy_m === null ? [] : [t("live.accuracy", { metres: Math.round(accuracy_m) })];
  return {
    title: `${nameOf(person)} · ${ageText(at_ms, now)}`,
    facts: [...accuracy, untilText(until_ms)].join(" · "),
  };
}

// --- on the map -------------------------------------------------------------------

export interface LiveMapHost {
  /** The map comes to the place of the conversation, or goes again: see `shown`. */
  arrange(): void;
  routeHere(at: LatLon): void;
  /** The user went back to the conversation, or the person is no longer seen. */
  closed(): void;
}

export class LiveMap {
  private people: LivePosition[] = [];
  /** Who is looked at in place of the conversation. */
  private looked: string | null = null;
  /** Whose menu was opened last, and its first lines. */
  private menu: { user: string; dot: HTMLElement; title: HTMLElement; facts: HTMLElement } | null = null;

  constructor(
    private readonly view: MapView,
    private readonly host: LiveMapHost,
  ) {
    view.onLive((user) => this.toggleMenu(user));
    // The place under the menu goes with the map.
    view.map.on("movestart", () => this.endMenu());
    $("live-back").addEventListener("click", () => this.back());
    $("live-route").addEventListener("click", () => this.routeTo(this.looked));
    leaveOnEscape(() => this.shown(), () => this.back());
  }

  /** Whether the map stands in place of the conversation for a person. */
  shown(): boolean {
    return this.looked !== null;
  }

  /** Draws these people as of now; what shows somebody who is gone closes. */
  show(people: LivePosition[]): void {
    this.people = people;
    const now = Date.now();
    this.view.setLive(
      people.map((person) => ({
        id: person.user,
        lat: person.lat,
        lon: person.lon,
        initial: initial(nameOf(person)),
        name: nameOf(person),
        age: ageText(person.at_ms, now),
        stale: stale(person.at_ms, now),
      })),
    );
    this.drawMenu();
    if (this.looked === null) return;
    if (this.find(this.looked) === undefined) this.back();
    else this.drawBar();
  }

  /** The map in place of the conversation, at the position of `user`. */
  look(user: string): void {
    const person = this.find(user);
    if (person === undefined) return;
    this.looked = user;
    this.drawBar();
    this.host.arrange();
    // The map has its size from here on.
    this.view.resize();
    this.view.showPreview([], [], false);
    this.view.jumpToPlace(person);
    $("live-back").focus({ preventScroll: true });
  }

  close(): void {
    if (this.looked === null) return;
    this.looked = null;
    this.endMenu();
    this.view.clearPreview();
    this.drawBar();
    this.host.arrange();
  }

  private back(): void {
    this.close();
    this.host.closed();
  }

  private find(user: string | null): LivePosition | undefined {
    return this.people.find((person) => person.user === user);
  }

  /** With the position as it is now, not as it was when the menu or the bar opened. */
  private routeTo(user: string | null): void {
    const person = this.find(user);
    if (person) this.host.routeHere({ lat: person.lat, lon: person.lon });
  }

  private drawBar(): void {
    const person = this.find(this.looked);
    $("live-bar").hidden = person === undefined;
    if (person === undefined) return;
    const { title, facts } = personLines(person, Date.now());
    $("live-back").textContent = t("messages.preview.back", { name: nameOf(person) });
    $("live-title").textContent = title;
    $("live-facts").textContent = facts;
  }

  // --- the menu of a dot ------------------------------------------------------------

  private toggleMenu(user: string): void {
    const sign = this.view.liveSign(user);
    if (sign === null) return;
    if (menuAt(sign.dot)) {
      closeMenu(sign.dot);
      return;
    }
    const head = el("div", "live-menu-head");
    const menu = { user, dot: sign.dot, title: el("b"), facts: el("span") };
    head.append(menu.title, menu.facts);
    this.menu = menu;
    this.fillMenu();
    openMenu(
      sign.dot,
      [{ id: "route", label: t("messages.routeHere"), icon: ATTACHMENT_ICONS.route, run: () => this.routeTo(user) }],
      () => this.view.map.getCanvas(),
      { id: "live-menu", head, around: [sign.dot, sign.label] },
    );
  }

  private fillMenu(): void {
    const person = this.find(this.menu?.user ?? null);
    if (this.menu === null || person === undefined) return;
    const { title, facts } = personLines(person, Date.now());
    this.menu.title.textContent = title;
    this.menu.facts.textContent = facts;
  }

  /** The open menu follows the person, and goes with them. */
  private drawMenu(): void {
    if (this.menu === null) return;
    if (this.find(this.menu.user) === undefined) {
      this.endMenu();
      return;
    }
    this.fillMenu();
    placeMenuAgain(this.menu.dot);
  }

  private endMenu(): void {
    if (this.menu !== null) closeMenu(this.menu.dot);
    this.menu = null;
  }
}
