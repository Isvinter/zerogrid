/**
 * "Senden an …": sends a tour, a route, a photo or a place from where it
 * stands. The dialog names what is sent and asks for one person and, if
 * wanted, a text. The area stays; the message line says that it was sent. If
 * it could not be, the dialog stays with the person and the text.
 */
import { isCommandError, messages, type Contact, type PlacePoint } from "./api";
import { t } from "./i18n";
import { attachmentHead, leftOutText } from "./message-attachment";
import { ChoiceList, closeOnEscape, type Choice } from "./message-choose";
import { byName } from "./messages-logic";

const $ = <T extends HTMLElement>(id: string): T => document.getElementById(id) as T;

/** Something of one's own that can be sent; a photo is one of a tour. */
export type Sendable =
  | { kind: "tour"; id: string }
  | { kind: "route"; id: string }
  | { kind: "photo"; id: string }
  | { kind: "point"; point: PlacePoint };

export interface SendToHost {
  signedIn(): boolean;
  /** The name of what is to be sent and a line about it; `null` if it is gone. */
  describe(what: Sendable): { title: string; facts: string } | null;
  /** A message went out: the conversations are read again. */
  sent(): void;
  showMessage(text: string): void;
  showError(error: unknown): void;
  clearMessage(): void;
  /** Logs an error and returns its text for the user. */
  describeError(error: unknown): string;
}

export class SendTo {
  /** Counts the openings and closings: what an older one began does nothing here any more. */
  private run = 0;
  private what: Sendable | null = null;
  private people: Contact[] = [];
  private sending = false;
  private readonly dialog = $<HTMLDialogElement>("send-to");
  private readonly text = $<HTMLTextAreaElement>("send-to-text");
  private readonly go = $<HTMLButtonElement>("send-to-go");
  private readonly list: ChoiceList;

  constructor(private readonly host: SendToHost) {
    this.list = new ChoiceList($("send-to-list"), () => this.showState(), "contact");
    this.text.placeholder = t("sendTo.text");
    this.text.setAttribute("aria-label", t("sendTo.text"));
    this.go.addEventListener("click", () => void this.send());
    $("send-to-cancel").addEventListener("click", () => this.leave());
    closeOnEscape(this.dialog, () => this.leave());
    // Keys in the dialog are not for what lies below it, e.g. the arrows for the large photo.
    this.dialog.addEventListener("keydown", (e) => e.stopPropagation());
  }

  /** Opens the dialog for `what` once the contacts are read. */
  open(what: Sendable): void {
    const shown = this.show(what);
    // Counted up by `show` before it waits.
    const { run } = this;
    shown.catch((e) => {
      if (run === this.run) this.host.showError(e);
    });
  }

  /** Closes the dialog and forgets what was entered, e.g. for another account. */
  close(): void {
    this.run++;
    this.what = null;
    this.people = [];
    this.sending = false;
    if (this.dialog.open) this.dialog.close();
    this.text.value = "";
    $("send-to-what").replaceChildren();
    this.list.show([], null);
  }

  private async show(what: Sendable): Promise<void> {
    this.close();
    this.host.clearMessage();
    const { run } = this;
    const people = await this.contacts();
    if (run !== this.run) return;
    const about = this.host.describe(what);
    if (about === null) return this.host.showMessage(t("error.not_found"));
    this.what = what;
    this.people = people ?? [];
    $("send-to-what").replaceChildren(attachmentHead(what.kind === "photo" ? "image" : what.kind, about.title, about.facts));
    const nobody = this.people.length === 0;
    const note = $("send-to-nobody");
    note.hidden = !nobody;
    note.textContent = t(people === null ? "messages.signedOut" : "messages.noContacts");
    for (const id of ["send-to-list", "send-to-text", "send-to-go"]) $(id).hidden = nobody;
    $("send-to-media-field").hidden = nobody || what.kind !== "tour";
    $<HTMLInputElement>("send-to-media").checked = true;
    $("send-to-cancel").textContent = t(nobody ? "sendTo.close" : "messages.cancel");
    this.fail("");
    const choices = this.people.map((one): Choice => ({ id: one.id, title: this.nameOf(one), facts: "", person: true }));
    const only = choices.length === 1 ? choices[0]!.id : null;
    this.list.show(choices, only);
    this.dialog.showModal();
    if (nobody) $("send-to-cancel").focus();
    else if (only !== null) this.text.focus();
    else this.list.focus();
  }

  /** Whom one can write to, by name; `null`: nobody is signed in. */
  private async contacts(): Promise<Contact[] | null> {
    if (!this.host.signedIn()) return null;
    try {
      return byName((await messages.contacts()).filter((one) => one.listed));
    } catch (e) {
      if (isCommandError(e) && e.code === "not_signed_in") return null;
      throw e;
    }
  }

  private nameOf(person: Contact): string {
    return person.name || t("messages.unknown");
  }

  private async send(): Promise<void> {
    const { what, run } = this;
    const peer = this.list.selected();
    const person = this.people.find((one) => one.id === peer);
    // A second click of a double click finds the first one sending, or the dialog closed.
    if (what === null || person === undefined || this.sending) return;
    this.sending = true;
    this.fail("");
    this.showState();
    let leftOut = 0;
    try {
      leftOut = await this.sendTo(what, person.id, this.text.value);
    } catch (e) {
      // Another account is open by now: it hears nothing of this.
      if (run !== this.run) return;
      this.sending = false;
      this.showState();
      this.fail(this.host.describeError(e));
      this.go.focus();
      return;
    }
    if (run !== this.run) return;
    this.close();
    const done = t("sendTo.done", { name: this.nameOf(person) });
    this.host.showMessage(leftOut === 0 ? done : `${done}. ${leftOutText(leftOut)}`);
    this.host.sent();
  }

  /** Resolves with how many photos and notes of a tour could not go along. */
  private async sendTo(what: Sendable, peer: string, text: string): Promise<number> {
    if (what.kind === "tour") {
      const withMedia = $<HTMLInputElement>("send-to-media").checked;
      return (await messages.sendTour(peer, what.id, withMedia, text)).left_out;
    }
    if (what.kind === "route") await messages.sendRoute(peer, what.id, text);
    else if (what.kind === "photo") await messages.sendPhoto(peer, what.id, text);
    else await messages.sendPoint(peer, what.point, text);
    return 0;
  }

  /**
   * "Abbrechen", `Escape` and another area. Not while it is being sent: the
   * dialog stays until the outcome is known, so that a failure finds the
   * text still there.
   */
  leave(): void {
    if (!this.sending) this.close();
  }

  /** While it is being sent nothing can be changed. */
  private showState(): void {
    this.go.disabled = this.sending || this.list.selected() === null;
    this.go.textContent = t(this.sending ? "messages.sending" : "messages.send");
    $<HTMLButtonElement>("send-to-cancel").disabled = this.sending;
    this.text.disabled = this.sending;
    $<HTMLInputElement>("send-to-media").disabled = this.sending;
    $("send-to-list").inert = this.sending;
  }

  private fail(text: string): void {
    const error = $("send-to-error");
    error.textContent = text;
    error.hidden = text === "";
  }
}
