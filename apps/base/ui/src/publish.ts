/**
 * The "Server" part of "Karten": where Base publishes regions to, the state of
 * each installed region on the server, and the regions only the server has.
 * The rows of the region list ask `stateOf` and `element`. Rendering only.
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
import { bytes } from "./format";
import { t, type MessageKey } from "./i18n";
import type { ConnectionState } from "./settings";

const $ = <T extends HTMLElement>(id: string): T => document.getElementById(id) as T;

export interface PublishPanelHost {
  /** The state of the connection to the server may have changed. */
  connectionChanged?(): void;
  /** The rows of the region list must be drawn again. */
  changed(): void;
  confirm(text: string): Promise<boolean>;
  showError(error: unknown): void;
  /** "Konto anmelden" or "Einladung einlösen" while this computer has no account. */
  openSignIn(mode: "other" | "invite"): void;
}

/** What the row of an installed region shows of the server; see `stateOf`. */
export interface PublishRow {
  text: string;
  /** Uploading or waiting: building, updating and deleting the region must wait. */
  busy: boolean;
  /** The upload in percent while it runs. */
  percent: number | null;
  button: { label: string; run: (region: RegionInfo) => void } | null;
  /** Why the button cannot be used (the status line), or `null`. */
  blocked: string | null;
  /** What went wrong the last time, in German. */
  error: string | null;
}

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

  /** `null` without an address: then the region list shows nothing of the server. */
  stateOf(id: string): PublishRow | null {
    const status = this.status;
    if (!status || status.address === "") return null;
    const error = this.errors.get(id) ?? null;
    const blocked = status.problem ? this.statusText() : null;
    const row = (text: string, button: PublishRow["button"] = null, busy = false, percent: number | null = null) => ({
      text,
      busy,
      percent,
      button,
      blocked: button && !busy ? blocked : null,
      error,
    });
    const cancel = { label: t("publish.cancel"), run: () => void this.cancel(id) };
    if (status.running?.region === id) {
      const { phase, done, total } = status.running;
      if (phase === "verifying") return row(t("publish.verifying"), null, true);
      const percent = total > 0 ? Math.floor((done * 100) / total) : 0;
      return row(t("publish.uploading", { percent }), cancel, true, percent);
    }
    if (status.queue.includes(id) || this.starting.has(id)) return row(t("publish.waiting"), cancel, true);
    // The state from before the upload is out of date: no button until the core tells the new one.
    const finishing = this.finishing.get(id);
    if (finishing) return row(finishing.text);
    const known = status.regions.find((region) => region.id === id);
    // Without the catalog of the server its state is not known.
    if (!known) {
      return row(status.problem ? this.statusText() : t("publish.state.not_published"), this.publishButton(false));
    }
    const text = t(`publish.state.${known.state}`);
    switch (known.state) {
      case "not_published":
        return row(text, this.publishButton(false));
      case "current":
        return row(text, { label: t("publish.remove"), run: (region) => void this.remove(region.id, region.name) });
      case "server_older":
        return row(text, { label: t("publish.update"), run: (region) => void this.start(region.id, false) });
      case "server_newer":
        return row(text, this.publishButton(true));
    }
  }

  /** The part of the row of `region` that tells what the server has. */
  element(region: RegionInfo, state: PublishRow): HTMLElement {
    const part = document.createElement("div");
    part.className = "publish-row";
    const text = document.createElement("div");
    text.className = "publish-text";
    text.textContent = state.text;
    part.append(text);
    if (state.percent !== null) {
      const bar = document.createElement("progress");
      bar.max = 100;
      bar.value = state.percent;
      part.append(bar);
    }
    // A region without files has nothing to publish.
    if (state.button && region.size > 0) {
      const line = document.createElement("div");
      line.className = "row";
      const button = document.createElement("button");
      button.className = "publish-button";
      button.textContent = state.button.label;
      const run = state.button.run;
      button.disabled = state.blocked !== null || this.removing.has(region.id);
      if (state.blocked) button.title = state.blocked;
      button.addEventListener("click", () => run(region));
      line.append(button);
      part.append(line);
    }
    if (state.error) {
      const error = document.createElement("p");
      error.className = "publish-error";
      error.textContent = state.error;
      part.append(error);
    }
    return part;
  }

  onProgress(progress: PublishProgress): void {
    const status = this.status;
    if (!status) return;
    const changedPhase = status.running?.region !== progress.region || status.running.phase !== progress.phase;
    status.running = progress;
    status.queue = status.queue.filter((id) => id !== progress.region);
    this.starting.delete(progress.region);
    if (changedPhase) {
      this.host.changed();
      return;
    }
    // Only the numbers changed: no new buttons under the pointer.
    const state = this.stateOf(progress.region);
    const item = document.querySelector<HTMLElement>(`#region-list li[data-id="${CSS.escape(progress.region)}"] .publish-row`);
    if (!state || !item) return;
    const text = item.querySelector(".publish-text");
    if (text) text.textContent = state.text;
    const bar = item.querySelector("progress");
    if (bar && state.percent !== null) bar.value = state.percent;
  }

  /** An entry may end after the same region was queued again: the core tells what is true now. */
  onDone(done: PublishDone): void {
    const shown = this.stateOf(done.region)?.text ?? "";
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

  private publishButton(replace: boolean): PublishRow["button"] {
    return { label: t("publish.publish"), run: (region) => void this.start(region.id, replace) };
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

  private renderServerOnly(): void {
    const status = this.status;
    const only = status && status.address !== "" ? status.server_only : [];
    $("publish-server-only").hidden = only.length === 0;
    const blocked = status?.problem ? this.statusText() : null;
    $("publish-server-only-list").replaceChildren(
      ...only.map((region) => {
        const item = document.createElement("li");
        item.dataset.id = region.id;
        const text = document.createElement("div");
        text.className = "text";
        const name = document.createElement("span");
        name.className = "name";
        name.textContent = region.name;
        const meta = document.createElement("span");
        meta.className = "meta";
        meta.textContent = bytes(region.size);
        text.append(name, meta);
        const error = this.errors.get(region.id);
        if (error) {
          const line = document.createElement("span");
          line.className = "publish-error";
          line.textContent = error;
          text.append(line);
        }
        const button = document.createElement("button");
        button.textContent = t("publish.remove");
        button.disabled = blocked !== null || this.removing.has(region.id);
        if (blocked) button.title = blocked;
        button.addEventListener("click", () => void this.remove(region.id, region.name));
        item.append(text, button);
        return item;
      }),
    );
  }
}
