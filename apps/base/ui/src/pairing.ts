/**
 * "Gerät verbinden": the dialog with the code, and the list of paired devices.
 * The code is the one QR code a device scans: it pairs and gives it the address.
 * The pairing key is only in the picture of the core; as text it is only here
 * with OUTDOOR_PAIR_CODE_COPY=1, and only for "Code kopieren".
 */
import { api, events, type Device, type PairingView, type ShareStatus, type TransferEvent } from "./api";
import { dateTime } from "./format";
import { t } from "./i18n";
import { copy } from "./share";

const $ = <T extends HTMLElement>(id: string): T => document.getElementById(id) as T;

export interface PairingHost {
  showMessage(text: string): void;
  showError(error: unknown): void;
  confirm(text: string): Promise<boolean>;
  /** Switches the share on if it is off; true if devices reach Base then. */
  ensureSharing(): Promise<boolean>;
  /** The number of paired devices changed. */
  devicesChanged?(count: number): void;
}

type Phase = "code" | "expired" | "done";

export class PairingPanel {
  /** The time of the page; the self-test sets it to see a code run out. */
  now: () => number = Date.now;
  /** Answers the question before a device is removed; for the self-test. */
  autoConfirm?: (question: string) => boolean;

  private readonly dialog = $<HTMLDialogElement>("pair-dialog");
  /** Counts the times the dialog was opened, so that late answers can be told. */
  private session = 0;
  /** The session whose end was dealt with. */
  private closedSession = 0;
  /** The highest number of a code shown in this session. */
  private shownId = 0;
  /** The code shown, to close it. */
  private currentId: number | null = null;
  private code: string | null = null;
  private timer: number | undefined;
  private opener: HTMLElement | null = null;
  /** The address the code was made for. */
  private address: string | null = null;
  private lastAddress: string | null = null;
  private devicesRead = 0;

  constructor(private readonly host: PairingHost) {
    $("pair-open").addEventListener("click", () => void this.connect());
    $("pair-close").addEventListener("click", () => this.close());
    $("pair-renew").addEventListener("click", () => void this.request(this.session));
    $("pair-copy").addEventListener("click", () => void this.copyCode());
    // Escape, the button and the end of sharing all end here.
    this.dialog.addEventListener("close", () => this.closed());
  }

  /**
   * Closes a code of an earlier page load, then follows the devices. Called
   * before anything else that can wait or fail, and awaited, so that the close
   * cannot reach the core after a code made from this page. A failure of either
   * part is shown and does not stop the page.
   */
  async start(): Promise<void> {
    try {
      await api.transferPairClose(null);
    } catch (e) {
      this.host.showError(e);
    }
    try {
      await events.onTransfer((event) => void this.onTransfer(event));
    } catch (e) {
      this.host.showError(e);
    }
  }

  /** What the share shows now: the button, the list, and whether a code still fits. */
  update(status: ShareStatus | null): void {
    const available = (status?.pairing ?? false) && (status?.running ?? false) && status?.url != null;
    // Always there once Base can take devices: it switches the share on itself.
    $("pair-open").hidden = !(status?.pairing ?? false);
    $("devices").hidden = !(status?.pairing ?? false);
    this.lastAddress = available ? (status?.selected ?? null) : null;
    // The core closed the code when sharing stopped or the address changed.
    if (!available || this.lastAddress !== this.address) this.close();
    if (status?.pairing) void this.refreshDevices();
    else {
      $("device-list").replaceChildren();
      this.host.devicesChanged?.(0);
    }
  }

  /** "Gerät verbinden": with the share off, it is switched on first. */
  private async connect(): Promise<void> {
    if (this.dialog.open) return;
    // Shows the address through `update` before the code is made for it.
    if (!(await this.host.ensureSharing())) return;
    await this.open();
  }

  /**
   * Another account is open, or none: the core ended an open code, so the
   * dialog closes, and the list shows the devices of the account.
   */
  async accountChanged(): Promise<void> {
    this.close();
    if (!$("devices").hidden) await this.refreshDevices();
  }

  private async open(): Promise<void> {
    if (this.dialog.open) return;
    this.session++;
    this.shownId = 0;
    this.currentId = null;
    this.address = this.lastAddress;
    this.opener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    this.show("code");
    this.clearCode();
    this.dialog.showModal();
    await this.request(this.session);
  }

  /** Asks for a code. An answer for a dialog that is gone, or older than one shown, is not shown. */
  private async request(session: number): Promise<void> {
    let view: PairingView;
    try {
      view = await api.transferPairStart();
    } catch (e) {
      if (session === this.session) this.close();
      this.host.showError(e);
      return;
    }
    if (session !== this.session || !this.dialog.open) {
      // Too late: nobody is looking. Closes this code only, not a newer one.
      api.transferPairClose(view.id).catch((e) => this.host.showError(e));
      return;
    }
    // The core made them in this order; an older one is no good any more.
    if (view.id < this.shownId) return;
    this.shownId = view.id;
    this.currentId = view.id;
    this.code = view.code;
    this.show("code");
    // The image comes from the core (`qr_svg`), not from outside.
    $("pair-qr").innerHTML = view.qr_svg;
    $("pair-copy").hidden = view.code === null;
    window.clearTimeout(this.timer);
    this.timer = window.setTimeout(() => this.expire(view.id), Math.max(0, view.expires_at_ms - this.now()));
  }

  /** The code ran out. The dialog stays and the core is not told: a late device is told "expired". */
  private expire(id: number): void {
    if (id !== this.currentId || !this.dialog.open) return;
    this.clearCode();
    this.show("expired");
    $("pair-renew").focus();
  }

  private show(phase: Phase): void {
    $("pair-code").hidden = phase !== "code";
    $("pair-expired").hidden = phase !== "expired";
    $("pair-done").hidden = phase !== "done";
  }

  /** Takes the code off the page: the picture and the text. */
  private clearCode(): void {
    window.clearTimeout(this.timer);
    $("pair-qr").replaceChildren();
    $("pair-copy").hidden = true;
    $("pair-copy-result").textContent = "";
    this.code = null;
  }

  /** Closes the dialog and takes the code off the page at once. */
  private close(): void {
    if (!this.dialog.open) return;
    this.dialog.close();
    this.closed();
  }

  /** Also runs for Escape, after the browser closed the dialog; then once only. */
  private closed(): void {
    // A dialog opened again meanwhile is not the one that was closed.
    if (this.dialog.open || this.session === this.closedSession) return;
    const id = this.currentId;
    // Late answers to this session's requests are told by the new number.
    this.session++;
    this.closedSession = this.session;
    this.currentId = null;
    this.clearCode();
    // Not without a number: a code asked for meanwhile must stay valid.
    if (id !== null) api.transferPairClose(id).catch((e) => this.host.showError(e));
    if (this.opener !== document.body) this.opener?.focus();
    this.opener = null;
  }

  /** The result is shown in the dialog: the message line lies behind its backdrop. */
  private async copyCode(): Promise<void> {
    if (this.code === null) return;
    const copied = await copy(this.code, this.dialog);
    const result = $("pair-copy-result");
    result.textContent = copied ? t("share.copied") : t("share.copy_failed");
    result.className = copied ? "hint" : "error";
  }

  private async onTransfer(event: TransferEvent): Promise<void> {
    if (event.kind !== "devices") return;
    await this.refreshDevices();
    const id = this.currentId;
    const session = this.session;
    if (id === null || !this.dialog.open || $("pair-done").hidden === false) return;
    try {
      const name = await api.transferPairCheck(id);
      // Only a device added since this code was made counts.
      if (name === null || session !== this.session || id !== this.currentId) return;
      this.clearCode();
      $("pair-done-text").textContent = t("pair.done", { name });
      this.show("done");
      $("pair-close").focus();
    } catch (e) {
      this.host.showError(e);
    }
  }

  async refreshDevices(): Promise<void> {
    const read = ++this.devicesRead;
    let devices: Device[];
    try {
      devices = await api.transferDevices();
    } catch (e) {
      this.host.showError(e);
      return;
    }
    // An older answer must not replace a newer one.
    if (read !== this.devicesRead) return;
    $("device-list").replaceChildren(...devices.map((device) => this.row(device)));
    this.host.devicesChanged?.(devices.length);
  }

  private row(device: Device): HTMLElement {
    const item = document.createElement("li");
    item.dataset.id = device.id;
    const text = document.createElement("div");
    text.className = "text";
    const name = document.createElement("span");
    name.className = "name";
    name.textContent = device.name;
    const meta = document.createElement("span");
    meta.className = "meta";
    const sent =
      device.last_sent_at_ms === null
        ? t("devices.never")
        : t("devices.sent", { date: dateTime(device.last_sent_at_ms) });
    meta.textContent = `${t("devices.paired", { date: dateTime(device.paired_at_ms) })} · ${sent}`;
    text.append(name, meta);
    const remove = document.createElement("button");
    remove.textContent = t("devices.remove");
    remove.addEventListener("click", () => void this.remove(device));
    item.append(text, remove);
    return item;
  }

  private async remove(device: Device): Promise<void> {
    const question = t("devices.remove.confirm", { name: device.name });
    const yes = this.autoConfirm ? this.autoConfirm(question) : await this.host.confirm(question);
    if (!yes) return;
    try {
      await api.transferDeviceRemove(device.id);
    } catch (e) {
      // The device may be gone anyway: show what happened, and what is left.
      this.host.showError(e);
    }
    await this.refreshDevices();
  }
}
