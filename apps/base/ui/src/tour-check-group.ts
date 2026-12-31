/** A group of "Touren prüfen": its title, the button that changes the ticked tours, and its rows. */
import type { Hint, Suspect } from "./api";
import { listRow } from "./action-bar";
import { button, make } from "./gear-form";
import { t } from "./i18n";
import { changeText, groupTitle, kilometres, rowFacts, type Group, type GroupRow } from "./tour-check-logic";

export interface CheckGroupHost {
  /** Name and day of a tour as the list has them; `null` if it has no such tour. */
  tour(id: string): { title: string; day: string } | null;
  open(id: string): void;
  tick(id: string, on: boolean): void;
  /** "Stimmt so" */
  fine(id: string): void;
  /** Its button. */
  change(): void;
}

interface Drawn {
  el: HTMLLIElement;
  /** What it shows, but for what `lock` and the tick change. */
  shape: string;
  tick: HTMLInputElement | null;
  fine: HTMLButtonElement;
}

export class CheckGroup {
  readonly el = make("div", "tour-check-group");
  /** Between title and button; only the first group has something there. */
  readonly head = make("div");
  readonly change: HTMLButtonElement;
  private readonly title = make("h3");
  private readonly list = make("ul", "zg-list");
  private drawn = new Map<string, Drawn>();

  constructor(
    private readonly hint: Hint,
    private readonly host: CheckGroupHost,
  ) {
    this.title.id = `tour-check-${hint}`;
    this.el.dataset.hint = hint;
    this.el.setAttribute("role", "group");
    this.el.setAttribute("aria-labelledby", this.title.id);
    this.change = button(`tour-check-change-${hint}`, "", "primary");
    this.change.addEventListener("click", () => host.change());
    // Without the points of a list, WebKit takes it for none.
    this.list.setAttribute("role", "list");
    this.el.append(this.title, this.head, this.change, this.list);
    this.el.hidden = true;
  }

  /** `null`: it is not shown. `locked` while its tours are being changed. */
  draw(group: Group | null, locked: boolean): void {
    const rows = group?.rows ?? [];
    this.el.hidden = group === null;
    this.title.textContent = groupTitle(this.hint, rows.length);
    if (this.hint === "longboard" || this.hint === "bike") {
      const count = group?.ticked.length ?? 0;
      this.change.textContent = changeText(this.hint, count);
      this.change.disabled = locked || count === 0;
      this.change.title = count === 0 ? t("tours.check.none_ticked") : locked ? t("tours.sports.running") : "";
    }
    this.change.hidden = rows.length === 0 || rows[0]!.ticked === null;
    this.fill(rows, locked);
  }

  /** Rows that look the same stay in the page as they are, with the focus and the pointer on them. */
  private fill(rows: GroupRow[], locked: boolean): void {
    const now = new Map<string, Drawn>();
    for (const { suspect, ticked } of rows) {
      const row = this.row(suspect, ticked !== null);
      if (!row) continue;
      if (row.tick) {
        row.tick.checked = ticked === true;
        row.tick.disabled = locked;
      }
      row.fine.disabled = locked;
      now.set(suspect.id, row);
    }
    const items = [...now.values()].map(({ el }) => el);
    for (const item of [...this.list.children]) if (!items.includes(item as HTMLLIElement)) item.remove();
    items.forEach((item, at) => {
      const there = this.list.children[at] ?? null;
      if (there !== item) this.list.insertBefore(item, there);
    });
    this.drawn = now;
  }

  private row(suspect: Suspect, ticks: boolean): Drawn | null {
    const { id } = suspect;
    const tour = this.host.tour(id);
    if (!tour) return null;
    const facts = `${tour.day} · ${kilometres(suspect.distance_m)} km`;
    const pace = rowFacts(suspect);
    const shape = JSON.stringify([tour.title, facts, pace, ticks]);
    const before = this.drawn.get(id);
    if (before?.shape === shape) return before;
    const tick = ticks ? this.tick(id, tour.title) : null;
    const fine = make("button", "", t("tours.check.fine"));
    fine.type = "button";
    fine.setAttribute("aria-label", t("tours.check.fine.label", { name: tour.title }));
    fine.addEventListener("click", () => this.host.fine(id));
    const el = listRow({
      key: id,
      title: tour.title,
      facts,
      lead: tick ?? undefined,
      selected: false,
      progress: [make("span", "", pace), fine],
      onClick: () => this.host.open(id),
    });
    // No choice of a listbox: a screen reader would leave out the tick and the button in it.
    el.setAttribute("role", "listitem");
    el.removeAttribute("aria-selected");
    return { el, shape, tick, fine };
  }

  private tick(id: string, name: string): HTMLInputElement {
    const tick = make("input");
    tick.type = "checkbox";
    tick.title = t("tours.check.tick", { name });
    tick.setAttribute("aria-label", tick.title);
    tick.addEventListener("click", (e) => e.stopPropagation());
    tick.addEventListener("change", () => this.host.tick(id, tick.checked));
    return tick;
  }
}
