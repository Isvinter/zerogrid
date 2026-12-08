/**
 * Publishing regions: where Base publishes to ("Verbindungen → Server"), the
 * state of each installed region on the server, and the list of regions only
 * the server has ("Nur auf dem Server", a click selects, its action stands in
 * the bar). The rows of "Meine Karten" ask `serverState` and `note` and act
 * through `run`. Rendering only.
 */
import {
  api,
  events,
  isCommandError,
  type CommandError,
  type PublishDone,
  type PublishProgress,
  type PublishStatus,
  type RegionInfo,
} from "./api";
import { fillList, listRow, setSelected, type BarContent } from "./action-bar";
import { bytes } from "./format";
import { t, type MessageKey } from "./i18n";
import type { ConnectionState } from "./settings";
import type { ServerState } from "./ui-logic";

const $ = <T extends HTMLElement>(id: string): T => document.getElementById(id) as T;

export interface PublishPanelHost {
  /** The state of the connection to the server may have changed. */
  connectionChanged?(): void;
  /** The rows of the region list must be drawn again. */
  changed(): void;
  /** Only the numbers of the upload of a region changed: its row and the bar follow, nothing is drawn again. */
  progressed(id: string): void;
  /** The bar of the selected row of "Nur auf dem Server"; `null` hides it. */
  showBar(content: BarContent | null): void;
  confirm(text: string): Promise<boolean>;
  showError(error: unknown): void;
  /** "Konto anmelden" or "Einladung einlösen" while this computer has no account. */
  openSignIn(mode: "other" | "invite"): void;
}

/** What the server part of a region says; see `note`. */
export interface PublishNote {
  /** "Wartet …", "Auf dem Server: aktuell", what is wrong with the server; empty without an address. */
  text: string;
  /** The upload in percent while it runs. */
  percent: number | null;
  /** What went wrong the last time, in German. */
  error: string | null;
  /**
   * Why the actions on the server cannot be used now (the server reports a
   * problem, the region is being removed), or, while it is busy, why it
   * cannot be cancelled; `null`: they can.
   */
  blocked: string | null;
}

/** The list the bar shows a row of. */
const OWNER = "server-only";

/** The German text for an error of an upload or a removal. */
export function publishErrorText(error: CommandError): string {
  const key = `error.${error.code}` as MessageKey;
  switch (error.code) {
    case "publish_no_space": {
      // The core tells the numbers only in its message.
      const [, needed, free] = /(\d+) bytes needed, (\d+) free/.exec(error.message) ?? [];
      return t(key, { needed: needed ? bytes(Number(needed)) : "?", free: free ? bytes(Number(free)) : "?" });
    }
    case "publish_rejected":
      return t(key, { files: error.message.replace(/^the server rejected /, "") });
    case "publish_no_server":
    case "publish_unreachable":
    case "publish_not_a_server":
    case "publish_wrong_key":
    case "publish_server_newer":
    case "publish_region_changed":
    case "publish_empty_region":
    case "publish_version_blocked":
    case "region_busy":
      return t(key);
    default:
      return `${t("error.unknown")} (${error.message})`;
  }
}

export class PublishPanel {
  private status: PublishStatus | null = null;
  /** Tells the answer of the newest request from older ones. */
  private request = 0;
  private checking = false;
  /** The last failure of an upload or a removal, by region. */
  private readonly errors = new Map<string, string>();
  /** Started here, but not yet in the queue the core told. */
  private readonly starting = new Set<string>();
  /**
   * Ended, but the overview that tells the new state is not shown yet: the text
   * shown last, without a button, and the request whose answer ends it.
   */
  private readonly finishing = new Map<string, { text: string; request: number }>();
  /** Being removed from the server. */
  private readonly removing = new Set<string>();
  /** The newest read of `refresh`, while it runs. */
  private reading: Promise<void> | null = null;
  /** The selected row of "Nur auf dem Server". */
  private selected: string | null = null;

  /** This computer has no account yet: the server may offer to sign in. */
  private noAccount = false;

  /** In self-tests: answers the questions instead of a dialog. */
  autoConfirm: ((question: string) => boolean) | null = null;

  constructor(private readonly host: PublishPanelHost) {
    $("publish-check").addEventListener("click", () => void this.check());
    $("account-first-login").addEventListener("click", () => this.host.openSignIn("other"));
    $("account-first-invite").addEventListener("click", () => this.host.openSignIn("invite"));
  }

  /** Whether this computer has no account; only then are the links to sign in shown. */
  setNoAccount(none: boolean): void {
    this.noAccount = none;
    this.renderSection();
  }

  async listen(): Promise<void> {
    await events.onPublishProgress((progress) => this.onProgress(progress));
    await events.onPublishDone((done) => this.onDone(done));
  }

  /** Reads what the server has; up to about 5 s when it cannot be reached. */
  async refresh(): Promise<void> {
    const request = ++this.request;
    const reading = this.read(request);
    this.reading = reading;
    try {
      await reading;
    } finally {
      if (this.reading === reading) this.reading = null;
    }
  }

  /**
   * Reads what the server has when its state comes into sight; a read that
   * runs already is enough, and none is started beside it.
   */
  refreshInSight(): Promise<void> {
    return this.reading ?? this.refresh();
  }

  private async read(request: number): Promise<void> {
    try {
      const status = await api.publishOverview();
      if (request === this.request) this.show(status, request);
    } catch (e) {
      if (request === this.request) {
        this.host.showError(e);
        this.settle(request);
      }
    }
  }

  /** The answer to `request` is in: what ended before it no longer waits for it. */
  private settle(request: number): void {
    let any = false;
    for (const [id, entry] of this.finishing) {
      if (entry.request <= request) {
        this.finishing.delete(id);
        any = true;
      }
    }
    if (any) this.host.changed();
  }

  /** Whether an overview of the core has been shown. */
  loaded(): boolean {
    return this.status !== null;
  }

  /** What the server has of the installed region `id`, as `regionRow` reads it. */
  serverState(id: string): ServerState {
    const status = this.status;
    if (!status || status.address === "") return "none";
    // Ended, but the new state is not told yet: no action until it is.
    if (this.busy(id) || this.finishing.has(id)) return "busy";
    const known = status.regions.find((region) => region.id === id);
    // Without the catalog of the server its state is not known.
    if (!known) return status.problem ? "unknown" : "not_published";
    return known.state;
  }

  /** What the server part of region `id` says; see `PublishNote`. */
  note(id: string): PublishNote {
    const status = this.status;
    const error = this.errors.get(id) ?? null;
    const note = (text: string, blocked: string | null = null, percent: number | null = null) => ({
      text,
      percent,
      error,
      blocked,
    });
    if (!status || status.address === "") return note("");
    if (status.running?.region === id) {
      const { phase, done, total } = status.running;
      if (phase === "verifying") return note(t("publish.verifying"), t("publish.verifying"));
      const percent = total > 0 ? Math.floor((done * 100) / total) : 0;
      return note(t("publish.uploading", { percent }), null, percent);
    }
    if (status.queue.includes(id) || this.starting.has(id)) return note(t("publish.waiting"));
    // The state from before the upload is out of date: the text shown last, nothing to do.
    const finishing = this.finishing.get(id);
    if (finishing) return note(finishing.text, finishing.text);
    const known = status.regions.find((region) => region.id === id);
    const text = known
      ? t(`publish.state.${known.state}`)
      : status.problem
        ? this.statusText()
        : t("publish.state.not_published");
    return note(text, this.blocked(id));
  }

  /** Runs an action of the bar or the row of `region`. */
  run(action: "publish" | "publish_update" | "unpublish" | "cancel_publish", region: RegionInfo): void {
    switch (action) {
      case "publish":
        void this.start(region.id, this.serverState(region.id) === "server_newer");
        break;
      case "publish_update":
        void this.start(region.id, false);
        break;
      case "unpublish":
        void this.remove(region.id, region.name);
        break;
      case "cancel_publish":
        void this.cancel(region.id);
        break;
    }
  }

  /** Uploading or waiting: building, updating and deleting the region must wait. */
  private busy(id: string): boolean {
    const status = this.status;
    return status?.running?.region === id || status?.queue.includes(id) === true || this.starting.has(id);
  }

  /** Why nothing can be done on the server with region `id` now, or `null`. */
  private blocked(id: string): string | null {
    if (this.removing.has(id)) return t("publish.removing");
    return this.status?.problem ? this.statusText() : null;
  }

  onProgress(progress: PublishProgress): void {
    const status = this.status;
    if (!status) return;
    const changedPhase = status.running?.region !== progress.region || status.running.phase !== progress.phase;
    status.running = progress;
    status.queue = status.queue.filter((id) => id !== progress.region);
    this.starting.delete(progress.region);
    // Only the numbers changed: no new buttons under the pointer.
    if (changedPhase) this.host.changed();
    else this.host.progressed(progress.region);
  }

  /** An entry may end after the same region was queued again: the core tells what is true now. */
  onDone(done: PublishDone): void {
    const shown = this.note(done.region).text;
    this.starting.delete(done.region);
    if (!done.error) this.errors.delete(done.region);
    else if (done.error.code !== "publish_cancelled") this.errors.set(done.region, publishErrorText(done.error));
    const status = this.status;
    if (status?.running?.region === done.region) status.running = null;
    // `refresh` takes its request number at once; its answer ends the wait.
    void this.refresh();
    this.finishing.set(done.region, { text: shown, request: this.request });
    this.host.changed();
  }

  // --- actions ---------------------------------------------------------------

  /** Stores address and key and asks the server. */
  private async check(): Promise<void> {
    const address = $<HTMLInputElement>("publish-address").value.trim();
    const key = $<HTMLInputElement>("publish-key");
    const request = ++this.request;
    this.checking = true;
    this.renderSection();
    try {
      const status = await api.publishSetTarget(address, key.value);
      // The key is not kept on the page.
      key.value = "";
      if (request === this.request) {
        $<HTMLInputElement>("publish-address").value = status.address;
        this.show(status, request);
      }
    } catch (e) {
      this.host.showError(e);
    } finally {
      this.checking = false;
      this.renderSection();
    }
  }

  private async start(id: string, replaceNewer: boolean): Promise<void> {
    if (replaceNewer && !(await this.confirm(t("publish.replace_confirm")))) return;
    this.errors.delete(id);
    this.starting.add(id);
    this.host.changed();
    try {
      await api.publishStart(id, replaceNewer);
    } catch (e) {
      this.starting.delete(id);
      this.errors.set(id, isCommandError(e) ? publishErrorText(e) : String(e));
      this.host.changed();
    }
  }

  private async cancel(id: string): Promise<void> {
    try {
      await api.publishCancel(id);
    } catch (e) {
      this.host.showError(e);
    }
  }

  private async remove(id: string, name: string): Promise<void> {
    if (!(await this.confirm(t("publish.remove_confirm", { name })))) return;
    this.errors.delete(id);
    this.removing.add(id);
    this.host.changed();
    this.renderServerOnly();
    try {
      await api.publishRemove(id);
    } catch (e) {
      this.errors.set(id, isCommandError(e) ? publishErrorText(e) : String(e));
    }
    this.removing.delete(id);
    await this.refresh();
  }

  private confirm(question: string): Promise<boolean> {
    return this.autoConfirm ? Promise.resolve(this.autoConfirm(question)) : this.host.confirm(question);
  }

  // --- rendering -------------------------------------------------------------

  private show(status: PublishStatus, request: number): void {
    this.status = status;
    for (const [id, entry] of this.finishing) if (entry.request <= request) this.finishing.delete(id);
    for (const id of [...status.queue, status.running?.region]) if (id) this.starting.delete(id);
    const address = $<HTMLInputElement>("publish-address");
    if (document.activeElement !== address) address.value = status.address;
    this.renderSection();
    this.host.changed();
  }

  /** The status line: connected, or what is wrong; empty without an address. */
  private statusText(): string {
    const status = this.status;
    if (!status || status.address === "") return "";
    if (status.problem) return t(`publish.problem.${status.problem}`);
    return status.free_bytes === null
      ? t("publish.connected")
      : t("publish.connected_free", { free: bytes(status.free_bytes) });
  }

  /** The connection to the server as "Verbindungen" shows it: stands, fails, or none. */
  connectionState(): ConnectionState {
    const status = this.status;
    if (!status || status.address === "") return { state: "off", text: t("connections.off") };
    if (status.problem) return { state: "error", text: this.statusText() };
    return { state: "on", text: this.statusText() };
  }

  private renderSection(): void {
    const key = $<HTMLInputElement>("publish-key");
    key.placeholder = this.status?.key_set ? t("publish.key_saved") : "";
    $<HTMLButtonElement>("publish-check").disabled = this.checking;
    const connection = this.connectionState();
    $("publish-status").textContent = this.checking ? t("publish.checking") : connection.text;
    $("publish-status").dataset.state = this.checking ? "off" : connection.state;
    this.host.connectionChanged?.();
    const offered = this.status !== null && this.status.address !== "" && this.status.accounts;
    $("account-first").hidden = this.checking || !this.noAccount || !offered;
    this.renderServerOnly();
  }

  /** Selects the row of "Nur auf dem Server" with `id` (`null`: none); the bar follows. */
  select(id: string | null): void {
    this.selected = id;
    for (const item of document.querySelectorAll<HTMLElement>("#publish-server-only-list > li")) {
      setSelected(item, item.dataset.id === id);
    }
    this.updateBar();
  }

  private serverOnly(): PublishStatus["server_only"] {
    const status = this.status;
    return status && status.address !== "" ? status.server_only : [];
  }

  private renderServerOnly(): void {
    const only = this.serverOnly();
    $("publish-server-only").hidden = only.length === 0;
    if (!only.some((region) => region.id === this.selected)) this.selected = null;
    fillList(
      $("publish-server-only-list"),
      only.map((region) => {
        const error = this.errors.has(region.id);
        return listRow({
          key: region.id,
          title: region.name,
          facts: bytes(region.size),
          mark: error ? t("maps.mark.error") : undefined,
          markDanger: error,
          selected: this.selected === region.id,
          onClick: () => this.select(this.selected === region.id ? null : region.id),
        });
      }),
    );
    this.updateBar();
  }

  private updateBar(): void {
    const region = this.serverOnly().find((r) => r.id === this.selected);
    if (!region) {
      this.selected = null;
      this.host.showBar(null);
      return;
    }
    this.host.showBar({
      owner: OWNER,
      key: region.id,
      title: region.name,
      error: this.errors.get(region.id),
      actions: [
        {
          id: "unpublish",
          label: t("publish.remove"),
          run: () => void this.remove(region.id, region.name),
          disabled: this.blocked(region.id) ?? undefined,
        },
      ],
      menu: [],
    });
  }
}
