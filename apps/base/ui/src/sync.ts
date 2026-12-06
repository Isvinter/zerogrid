/**
 * The synchronisation of tours as the page shows it: the status line with
 * "Jetzt abgleichen" in the section "Konto", and the sign of each tour in the
 * list. The core runs the rounds by itself; this only reads and shows.
 */
import { relativeTime } from "./account";
import { api, isCommandError, type SyncBacklog, type SyncState, type SyncStatus } from "./api";
import { t } from "./i18n";
import { SYNC_ICONS } from "./icons";

/** How often the time in "✓ abgeglichen vor 5 Minuten" is brought up to date. */
const TICK_MS = 30_000;

/** The first line: what the synchronisation does or what went wrong, else when it last went well. */
export function syncStatusText(s: SyncStatus, now = Date.now()): string {
  if (s.phase === "running") return t("sync.running");
  if (s.problem !== null) return t(`sync.problem.${s.problem}`);
  return s.last_ok_ms === null ? t("sync.never") : t("sync.done", { when: relativeTime(s.last_ok_ms, now) });
}

/**
 * The second line: what is still to be done, and entries with a problem, parts
 * of 0 left out; empty if nothing is. It shows also under "✓ abgeglichen …".
 */
export function syncBacklogText(backlog: SyncBacklog): string {
  return (["entries", "uploads", "downloads", "elsewhere", "problems"] as const)
    .filter((part) => backlog[part] > 0)
    .map((part) => t(`sync.backlog.${part}.${backlog[part] === 1 ? "one" : "many"}`, { n: backlog[part] }))
    .join(" · ");
}

/** The sign of a tour, flight or route in a list, with its tooltip; `null` for none (no account). */
export function syncBadge(state: SyncState | undefined): HTMLElement | null {
  if (state === undefined) return null;
  const badge = document.createElement("span");
  badge.className = "tour-sync";
  badge.dataset.state = state;
  badge.innerHTML = SYNC_ICONS[state];
  const label = t(`sync.badge.${state}`);
  badge.title = label;
  badge.setAttribute("role", "img");
  badge.setAttribute("aria-label", label);
  return badge;
}

/**
 * The status line, the line of what is still to be done and "Jetzt
 * abgleichen", made in `host`. It shows nothing while no account is open.
 */
export class SyncStatusLine {
  private readonly line: HTMLElement;
  private readonly backlog: HTMLElement;
  private readonly button: HTMLButtonElement;
  private status: SyncStatus | null = null;
  /** The open account; `null`: nothing is shown. */
  private user: string | null = null;
  /** Counts reads and events: an answer older than what is shown is dropped. */
  private seen = 0;
  private timer: number | undefined;

  constructor(private readonly host: HTMLElement) {
    this.line = document.createElement("p");
    this.line.id = "sync-status";
    this.line.setAttribute("role", "status");
    this.backlog = document.createElement("p");
    this.backlog.id = "sync-backlog";
    this.button = document.createElement("button");
    this.button.id = "sync-now";
    this.button.type = "button";
    this.button.textContent = t("sync.now");
    this.button.addEventListener("click", () => void this.syncNow());
    const row = document.createElement("div");
    row.className = "row";
    row.append(this.button);
    host.replaceChildren(this.line, this.backlog, row);
    this.render();
  }

  /** Whose account is open; `null` for none or a locked one. Another account reads its status anew. */
  setAccount(user: string | null): void {
    if (user === this.user) return;
    this.user = user;
    this.status = null;
    this.seen++;
    this.render();
    if (user !== null) void this.refresh();
  }

  /** Reads the status from the core. */
  async refresh(): Promise<void> {
    if (this.user === null) return;
    const read = ++this.seen;
    try {
      const status = await api.syncStatus();
      if (read === this.seen) this.show(status);
    } catch (e) {
      // Shown again with the next event; nothing of it is for the user.
      api.log("error", `sync status: ${isCommandError(e) ? e.code : String(e)}`);
    }
  }

  /** What `sync:status` told: it is newer than any read still on its way. */
  apply(status: SyncStatus): void {
    this.seen++;
    this.show(status);
  }

  private show(status: SyncStatus): void {
    this.status = status;
    this.render();
  }

  private async syncNow(): Promise<void> {
    if (this.button.disabled) return;
    try {
      await api.syncNow();
    } catch (e) {
      api.log("error", `sync now: ${isCommandError(e) ? e.code : String(e)}`);
    }
  }

  private render(): void {
    window.clearTimeout(this.timer);
    const status = this.user === null ? null : this.status;
    this.host.hidden = status === null;
    if (status === null) return;
    this.line.textContent = syncStatusText(status);
    this.line.classList.toggle("problem", status.phase !== "running" && status.problem !== null);
    const backlog = syncBacklogText(status.backlog);
    this.backlog.textContent = backlog;
    this.backlog.hidden = backlog === "";
    this.button.disabled = status.phase === "running";
    // "vor 1 Minute" becomes "vor 2 Minuten" without anything happening.
    if (status.last_ok_ms !== null) this.timer = window.setTimeout(() => this.render(), TICK_MS);
  }
}
