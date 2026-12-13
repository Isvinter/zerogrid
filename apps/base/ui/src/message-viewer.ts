/** A picture of a message in full size, over the whole window; a click or Esc closes it. */
import { messageMediaUrl, type MessageView } from "./api";
import { t } from "./i18n";
import { PHOTO_ICONS } from "./icons";
import { closeOnEscape } from "./message-choose";

const $ = <T extends HTMLElement>(id: string): T => document.getElementById(id) as T;

export class MessageViewer {
  private shown: string | null = null;
  private readonly dialog = $<HTMLDialogElement>("messages-viewer");
  private readonly image = $<HTMLImageElement>("messages-viewer-image");

  /** `closed`: the user closed the picture of this message. */
  constructor(private readonly closed: (message: string) => void) {
    const close = $("messages-viewer-close");
    close.innerHTML = PHOTO_ICONS.close;
    close.title = t("messages.image.close");
    close.setAttribute("aria-label", t("messages.image.close"));
    this.dialog.addEventListener("click", () => this.leave());
    closeOnEscape(this.dialog, () => this.leave());
    this.image.addEventListener("error", () => {
      if (this.shown === null) return;
      this.image.hidden = true;
      $("messages-viewer-failed").hidden = false;
    });
  }

  open(message: MessageView, title: string, label: string): void {
    this.shown = message.id;
    $("messages-viewer-title").textContent = title;
    this.dialog.setAttribute("aria-label", label);
    $("messages-viewer-failed").hidden = true;
    this.image.hidden = false;
    this.image.alt = label;
    this.image.src = messageMediaUrl(message.id);
    if (!this.dialog.open) this.dialog.showModal();
  }

  /** The conversation was read again: the picture of a message that is gone closes. */
  follow(thread: MessageView[]): void {
    if (this.shown !== null && !thread.some((message) => message.id === this.shown)) this.close();
  }

  close(): void {
    this.shown = null;
    if (this.dialog.open) this.dialog.close();
    this.image.removeAttribute("src");
  }

  private leave(): void {
    const { shown } = this;
    this.close();
    if (shown !== null) this.closed(shown);
  }
}
