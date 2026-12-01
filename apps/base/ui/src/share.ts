/** "Im Heimnetz freigeben" in the "Karten" panel: switch, port, address, QR code, firewall hint. Rendering only. */
import { api, events, type ShareStatus } from "./api";
import { t } from "./i18n";
import type { PairingPanel } from "./pairing";

const $ = <T extends HTMLElement>(id: string): T => document.getElementById(id) as T;

export interface SharePanelHost {
  showMessage(text: string, kind?: "info" | "error"): void;
  showError(error: unknown): void;
}

/**
 * Copies `text`; true only if that worked. The fallback needs a field that is
 * selectable, so it goes into `parent`: an open modal dialog makes the rest of
 * the page inert. The field is removed at once, also after an error.
 */
export async function copy(text: string, parent: HTMLElement = document.body): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    // Without the clipboard API, or refused: select a field and copy the old way.
  }
  const area = document.createElement("textarea");
  area.value = text;
  area.readOnly = true;
  area.setAttribute("aria-hidden", "true");
  area.style.cssText = "position:fixed;left:-9999px;top:0;opacity:0";
  parent.append(area);
  try {
    area.focus();
    area.select();
    return document.execCommand("copy");
  } catch {
    return false;
  } finally {
    area.remove();
  }
}

export class SharePanel {
  private status: ShareStatus | null = null;
  private busy = false;
  /** The failures of the start with Base and of the receiver are shown once. */
  private reported = false;

  constructor(
    private readonly host: SharePanelHost,
    private readonly pairing: PairingPanel,
  ) {
    $("share-on").addEventListener("change", () => void this.toggle());
    $("share-autostart").addEventListener("change", () => void this.saveAutostart());
    $("share-address").addEventListener("change", () => void this.chooseAddress());
    $("share-url-copy").addEventListener("click", () => void this.copy("share-url"));
    $("share-firewall-copy").addEventListener("click", () => void this.copy("share-firewall"));
  }

  /** Follows the start with Base, which ends at any time after the window is built. */
  async listen(): Promise<void> {
    await events.onShareChanged(() => void this.refresh());
  }

  async refresh(): Promise<void> {
    try {
      this.status = await api.shareStatus();
      this.report(this.status);
    } catch (e) {
      this.host.showError(e);
    }
    this.render();
  }

  private report(status: ShareStatus): void {
    const failure = status.autostart_error ?? status.transfer_error;
    if (failure === null || this.reported) return;
    this.reported = true;
    this.host.showError(failure);
  }

  /** Only stores the setting. If that fails, the switch shows what is stored. */
  private async saveAutostart(): Promise<void> {
    const on = $<HTMLInputElement>("share-autostart").checked;
    try {
      await api.shareSetAutostart(on);
      if (this.status) this.status.autostart = on;
    } catch (e) {
      this.host.showError(e);
    }
    this.render();
  }

  private async toggle(): Promise<void> {
    const on = $<HTMLInputElement>("share-on").checked;
    this.busy = true;
    this.render();
    try {
      if (on) {
        const port = Number($<HTMLInputElement>("share-port").value);
        if (!Number.isInteger(port) || port < 1 || port > 65535) {
          this.host.showMessage(t("share.port_invalid"));
        } else {
          this.status = await api.shareStart(port, null);
        }
      } else {
        await api.shareStop();
        this.status = await api.shareStatus();
      }
    } catch (e) {
      // A taken port: the switch stays off.
      this.host.showError(e);
      this.status = await api.shareStatus().catch(() => this.status);
    }
    this.busy = false;
    this.render();
  }

  private async chooseAddress(): Promise<void> {
    if (!this.status?.running) return;
    try {
      this.status = await api.shareStart(this.status.port, $<HTMLSelectElement>("share-address").value);
    } catch (e) {
      this.host.showError(e);
    }
    this.render();
  }

  private async copy(id: string): Promise<void> {
    if (await copy($(id).textContent ?? "")) this.host.showMessage(t("share.copied"));
    else this.host.showMessage(t("share.copy_failed"), "error");
  }

  private render(): void {
    const status = this.status;
    const running = status?.running ?? false;
    const toggle = $<HTMLInputElement>("share-on");
    toggle.checked = running;
    toggle.disabled = status === null || this.busy;
    const autostart = $<HTMLInputElement>("share-autostart");
    autostart.checked = status?.autostart ?? false;
    autostart.disabled = status === null;
    this.pairing.update(status);
    const port = $<HTMLInputElement>("share-port");
    port.disabled = running || this.busy;
    // Keep what the user typed while the share is off.
    if (status && (running || port.value === "")) port.value = String(status.port);

    const shown = running && status?.url != null;
    $("share-none").hidden = !running || shown;
    $("share-none").textContent = running && !shown ? t("share.no_address") : "";
    $("share-details").hidden = !shown;
    if (!status || !shown) return;

    const select = $<HTMLSelectElement>("share-address");
    select.replaceChildren(
      ...status.addresses.map((address) => {
        const option = document.createElement("option");
        option.value = address.ip;
        option.textContent = `${address.ip} (${address.interface})`;
        return option;
      }),
    );
    select.value = status.selected ?? "";
    $("share-address-field").hidden = status.addresses.length <= 1;
    $("share-url").textContent = status.url;
    // The image comes from the core (`qr_svg`), not from outside.
    $("share-qr").innerHTML = status.qr_svg ?? "";
    $("share-firewall").textContent = status.firewall_hint ?? "";
  }
}
