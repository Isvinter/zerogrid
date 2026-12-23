/**
 * The area "Nachrichten": the conversations in the sidebar, the open one in
 * place of the map. Like "Ausrüstung", the page keeps no copy that it updates
 * by itself: after sending, deleting and every round of the synchronisation
 * that took messages it reads the core again and draws from that. What is
 * typed stays; message texts are only ever set as text.
 */
import { closeMenu, openMenu } from "./action-bar";
import {
  isCommandError,
  messages,
  type ChatSummary,
  type Contact,
  type LatLon,
  type LivePosition,
  type MessageView,
  type PlacePoint,
} from "./api";
import { currentLocale, t } from "./i18n";
import { ATTACHMENT_ICONS, MESSAGE_ICONS } from "./icons";
import { untilText } from "./live";
import { ageText, runningBegin, stale } from "./live-logic";
import { el, imageLabel, leftOutText, renderAttachment, words, type AttachmentActions } from "./message-attachment";
import { ChooseDialog, type Choice } from "./message-choose";
import { MessageViewer } from "./message-viewer";
import { MessagesThread } from "./messages-thread";
import { badge, callLine, canSend, initial, pickable, preview, dayLabel, takenState, textGivenBack, toNotify } from "./messages-logic";

const $ = <T extends HTMLElement>(id: string): T => document.getElementById(id) as T;

/** A longer time than this a timer does not take. */
const TIMEOUT_MAX_MS = 2 ** 31 - 1;

function clock(ms: number): string {
  return new Date(ms).toLocaleTimeString(currentLocale(), { hour: "2-digit", minute: "2-digit" });
}

/** The time of a conversation in the list: the clock today, else "Gestern" or the date. */
function when(ms: number, now: number): string {
  const label = dayLabel(ms, now, words());
  return label === t("messages.today") ? clock(ms) : label;
}

/** What the area needs of the rest of Base. */
export interface MessagesHost {
  showError(error: unknown): void;
  showMessage(text: string): void;
  /** What was said about an earlier try goes. */
  clearMessage(): void;
  confirm(text: string): Promise<boolean>;
  /** The counter on the rail button; "" hides it. */
  setCount(text: string): void;
  /** A notice of the system while the window is not in front. */
  notify(title: string, body: string): void;
  /** Shows a point, route or tour on the map in place of the conversation with `name`. */
  look(message: MessageView, name: string): void;
  /** Lets the user choose a place on the map in place of the conversation. */
  pickPoint(send: (point: PlacePoint) => void, cancelled: () => void): void;
  /** The conversation is to be seen: whatever shows the map in its place ends, also what is still being read for it. */
  leaveMap(): void;
  /** Where this person is who sends the live position, if known. */
  live(peer: string): LivePosition | null;
  /** Shows this person on the map in place of the conversation. */
  lookLive(peer: string): void;
  /** The open conversation as it was just read. */
  threadRead(thread: MessageView[]): void;
  routeHere(point: LatLon): void;
  /** Opens the own tour or route where it lives. */
  reveal(kind: "tour" | "route", id: string): void;
  /** An own tour or route was made from a message, or got more photos. */
  takenOver(kind: "tour" | "route", id: string): void;
  /** Asks for a picture; `null`: none. */
  pickPicture(): Promise<string | null>;
  /** The own tours (no flights) or saved routes, to choose one to send. */
  choices(kind: "tour" | "route"): Promise<Choice[]>;
}

export class MessagesView {
  private active = false;
  /** The area is open, but the map stands in place of the conversation. */
  private covered = false;
  /** Counts the changes of whose messages are shown: what an older one began says nothing here any more. */
  private epoch = 0;
  private signedIn = false;
  /** The open conversation (the other's id); `null` shows the hint. */
  private peer: string | null = null;
  private chats: ChatSummary[] = [];
  /** Whether `chats` holds a load of this account: before it, nothing is told. */
  private loaded = false;
  private contacts: Contact[] = [];
  private thread: MessageView[] = [];
  /** What was typed per conversation; goes with the account. */
  private readonly drafts = new Map<string, string>();
  /** Counts the loads: only the answer of the newest one is drawn. */
  private loads = 0;
  /** How many messages are on their way or wait for their turn, and the newest of them: one goes after the other. */
  private sending = 0;
  private sends: Promise<void> = Promise.resolve();
  /** How many of them are larger than text; the hint says so. */
  private attaching = 0;
  /** The messages being taken over: a second click does nothing. */
  private readonly taking = new Set<string>();
  private readonly conversation: MessagesThread;
  private readonly viewer: MessageViewer;
  private readonly chooser = new ChooseDialog();
  /** Runs when the live position announced in the open conversation is over. */
  private liveOver: number | undefined;
  /** Answers the questions before deleting in place of the dialog (self-tests). */
  autoConfirm: ((question: string) => boolean) | null = null;
  /** The picture "Bild …" takes in place of the dialog for files (self-tests). */
  autoPicture: string | null = null;

  constructor(private readonly deps: MessagesHost) {
    const actions: AttachmentActions = {
      openImage: (message) => this.openImage(message),
      look: (message) => this.deps.look(message, this.openName()),
      routeHere: ({ lat, lon }) => this.deps.routeHere({ lat, lon }),
      takeOver: (message) => void this.takeOver(message),
      reveal: (kind, id) => this.deps.reveal(kind, id),
      fetch: (message) => void this.fetch(message.id),
      taken: (message) => this.takenState(message),
    };
    this.conversation = new MessagesThread($("messages-thread"), {
      item: (message, attachment) => this.item(message, attachment),
      attachment: (message) => renderAttachment(message, this.openName(), actions),
      about: (message) => (message.attachment === null ? null : [this.openName(), this.takenState(message)]),
    });
    this.viewer = new MessageViewer((id) => this.conversation.focus(id, "open-image"));
    const plus = $("messages-plus");
    plus.innerHTML = ATTACHMENT_ICONS.plus;
    plus.title = t("messages.plus");
    plus.setAttribute("aria-label", t("messages.plus"));
    plus.addEventListener("click", () => this.togglePlus());
    $("messages-live").querySelector(".messages-live-sign")!.innerHTML = ATTACHMENT_ICONS.live;
    $("messages-live").title = t("messages.showPoint");
    $("messages-live").insertAdjacentHTML("beforeend", ATTACHMENT_ICONS.map);
    $("messages-live").addEventListener("click", () => {
      if (this.peer !== null) this.deps.lookLive(this.peer);
    });
    const input = $<HTMLTextAreaElement>("messages-input");
    input.placeholder = t("messages.placeholder");
    input.setAttribute("aria-label", t("messages.placeholder"));
    input.addEventListener("input", () => {
      if (this.peer !== null) this.drafts.set(this.peer, input.value);
      this.fitInput();
      this.showSendState();
    });
    input.addEventListener("keydown", (e) => {
      if (e.key === "Enter" && !e.shiftKey && !e.isComposing) {
        e.preventDefault();
        void this.send();
      }
    });
    $("messages-send").addEventListener("click", () => void this.send());
    $("messages-new").addEventListener("click", () => this.togglePick());
    $("messages-clear").addEventListener("click", () => void this.clear());
    // Back in front: the open conversation counts as read now.
    window.addEventListener("focus", () => void this.markRead());
    document.addEventListener("visibilitychange", () => void this.markRead());
  }

  /**
   * Whether the area is open, and whether the map stands in place of the
   * conversation (`covered`). Loads when the conversation comes into sight;
   * with the area closed, the picker closes.
   */
  setActive(active: boolean, covered = false): void {
    this.conversation.leave();
    this.active = active;
    this.covered = covered;
    $("messages-pane").hidden = !active || covered;
    if (!active) {
      this.closePick();
      this.closeOpen();
    } else if (!covered) {
      this.conversation.comeBack();
      void this.refresh();
    }
  }

  /** Whose messages are shown changed: selection, drafts and lists go. Call `refresh` after it. */
  reset(signedIn: boolean): void {
    this.epoch++;
    this.deps.leaveMap();
    this.closeOpen();
    this.sending = 0;
    this.sends = Promise.resolve();
    this.attaching = 0;
    this.taking.clear();
    this.loads++;
    this.signedIn = signedIn;
    this.peer = null;
    this.chats = [];
    this.loaded = false;
    this.contacts = [];
    this.thread = [];
    this.drafts.clear();
    $<HTMLTextAreaElement>("messages-input").value = "";
    this.closePick();
    this.render(true);
    this.deps.setCount("");
  }

  /** What stands above the conversation: the menu, the choice, the large picture. */
  private closeOpen(): void {
    closeMenu($("messages-plus"));
    this.chooser.close();
    this.viewer.close();
  }

  /** Back from the map: the focus on the button that led there. */
  focusLook(id: string): void {
    this.conversation.focus(id, "look", "show-point");
  }

  /** Back from the map with a person on it: the focus on the button that led there, or in the field. */
  focusLive(): void {
    const button = $<HTMLButtonElement>("messages-live");
    (button.hidden || button.disabled ? $("messages-input") : button).focus({ preventScroll: true });
  }

  /** Reads list, open conversation and counter again; draws the area if it is in sight. */
  async refresh(toEnd = false): Promise<void> {
    const number = ++this.loads;
    if (!this.signedIn) {
      this.render(toEnd);
      this.deps.setCount("");
      return;
    }
    try {
      const peer = this.peer;
      const [contacts, chats, unread, thread] = await Promise.all([
        messages.contacts(),
        messages.chats(),
        messages.unread(),
        peer === null ? Promise.resolve([]) : messages.list(peer),
      ]);
      if (number !== this.loads) return;
      // Compared in the load that lands: a newer one may have overtaken an older.
      const due = toNotify(this.loaded ? this.chats : null, chats, document.hasFocus());
      this.contacts = contacts;
      this.chats = chats;
      this.loaded = true;
      if (peer === this.peer) this.thread = thread;
      this.deps.setCount(badge(unread));
      this.render(toEnd);
      this.followThread();
      for (const chat of due) this.deps.notify(this.nameOf(chat.peer), preview(chat, words()));
      void this.markRead();
    } catch (e) {
      if (number !== this.loads) return;
      if (isCommandError(e) && e.code === "not_signed_in") {
        this.signedIn = false;
        this.deps.leaveMap();
        this.closeOpen();
        this.render(toEnd);
        this.deps.setCount("");
        return;
      }
      this.deps.showError(e);
    }
  }

  /**
   * A round took messages or read marks (of the conversations whose ids the
   * event names) or changed the contacts: reads again. New messages out of
   * sight are told by the load that lands (see `toNotify`), whatever started it.
   */
  async synced(): Promise<void> {
    await this.refresh();
  }

  // --- drawing ----------------------------------------------------------------

  private render(toEnd: boolean): void {
    this.renderList();
    this.renderPane(toEnd);
    this.showLive();
  }

  /** Who sends the live position now: the signs in the list and the button at the name. */
  showLive(): void {
    for (const row of $("messages-chats").querySelectorAll<HTMLElement>("[data-chat]")) {
      const sends = this.deps.live(row.dataset.chat ?? "") !== null;
      (row.querySelector(".messages-live-mark") as HTMLElement).hidden = !sends;
    }
    window.clearTimeout(this.liveOver);
    const now = Date.now();
    const position = this.peer === null ? null : this.deps.live(this.peer);
    const begin = runningBegin(this.thread, now);
    const button = $<HTMLButtonElement>("messages-live");
    const focused = document.activeElement === button;
    button.hidden = position === null && begin === null;
    button.disabled = position === null;
    button.classList.toggle("old", position !== null && stale(position.at_ms, now));
    const title = t("live.title");
    $("messages-live-title").textContent = position === null ? title : `${title} · ${ageText(position.at_ms, now)}`;
    $("messages-live-until").textContent = ` · ${position === null ? t("live.noPosition") : untilText(position.until_ms)}`;
    if (focused && (button.hidden || button.disabled)) this.focusLive();
    // Without a position nobody tells when its time is over.
    if (position === null && begin !== null && begin.until_ms !== null) {
      this.liveOver = window.setTimeout(() => this.showLive(), Math.min(begin.until_ms - now, TIMEOUT_MAX_MS));
    }
  }

  /** What shows something of a message follows it, or closes if it is gone. */
  private followThread(): void {
    this.viewer.follow(this.thread);
    this.deps.threadRead(this.thread);
  }

  /** The name of the other of the open conversation. */
  private openName(): string {
    return this.peer === null ? "" : this.nameOf(this.peer);
  }

  private nameOf(peer: string): string {
    const contact = this.contacts.find((c) => c.id === peer);
    const chat = this.chats.find((c) => c.peer === peer);
    return contact?.name || chat?.name || t("messages.unknown");
  }

  /** Whether one may write to `peer`: only to a contact the server still lists. */
  private writable(peer: string): boolean {
    return this.contacts.some((c) => c.id === peer && c.listed);
  }

  private renderList(): void {
    const empty = $("messages-empty");
    const list = $("messages-chats");
    ($("messages-new").parentElement as HTMLElement).hidden = !this.signedIn;
    list.replaceChildren();
    if (!this.signedIn) {
      empty.textContent = t("messages.signedOut");
      empty.hidden = false;
      list.hidden = true;
      this.closePick();
      return;
    }
    const anyone = this.contacts.some((c) => c.listed);
    empty.hidden = this.chats.length > 0;
    empty.textContent = anyone ? t("messages.empty") : t("messages.noContacts");
    list.hidden = this.chats.length === 0;
    const now = Date.now();
    for (const chat of this.chats) {
      const name = this.nameOf(chat.peer);
      const row = this.row(name, chat.peer === this.peer);
      row.dataset.chat = chat.peer;
      if (chat.unread > 0) row.classList.add("unread");
      const text = row.querySelector(".zg-list-text") as HTMLElement;
      const top = text.firstElementChild as HTMLElement;
      const mark = el("span", "messages-live-mark");
      mark.innerHTML = ATTACHMENT_ICONS.live;
      mark.title = t("live.sends");
      mark.setAttribute("role", "img");
      mark.setAttribute("aria-label", t("live.sends"));
      mark.hidden = true;
      top.append(mark);
      top.append(el("span", "messages-chat-time", when(chat.last_at_ms, now)));
      const bottom = el("span", "messages-chat-line");
      bottom.append(el("span", "messages-chat-preview", preview(chat, words())));
      const count = badge(chat.unread);
      if (count !== "") bottom.append(el("span", "badge", count));
      text.append(bottom);
      row.addEventListener("click", () => this.open(chat.peer));
      list.append(row);
    }
    if (!$("messages-pick").hidden) this.renderPick();
  }

  /** A row of the list: the first letter, the name in a line of its own. */
  private row(name: string, selected: boolean): HTMLLIElement {
    const row = el("li", "zg-list-row messages-chat");
    row.setAttribute("role", "option");
    row.tabIndex = 0;
    row.setAttribute("aria-selected", String(selected));
    if (selected) row.dataset.selected = "";
    const head = el("div", "zg-list-head");
    const letter = el("span", "messages-initial", initial(name));
    letter.setAttribute("aria-hidden", "true");
    const text = el("span", "zg-list-text");
    const top = el("span", "messages-chat-line");
    top.append(el("span", "zg-list-title", name));
    text.append(top);
    head.append(letter, text);
    row.append(head);
    row.addEventListener("keydown", (e) => {
      if (e.key === "Enter" || e.key === " ") {
        e.preventDefault();
        row.click();
      }
    });
    return row;
  }

  private renderPane(toEnd: boolean): void {
    const open = this.signedIn && this.peer !== null;
    $("messages-none").hidden = open || !this.signedIn;
    $("messages-open").hidden = !open;
    if (!open || this.peer === null) {
      this.conversation.draw([], true);
      return;
    }
    const peer = this.peer;
    const name = this.nameOf(peer);
    $("messages-initial").textContent = initial(name);
    $("messages-name").textContent = name;
    $<HTMLButtonElement>("messages-clear").disabled = this.thread.length === 0;

    this.conversation.draw(this.thread, toEnd);

    const input = $<HTMLTextAreaElement>("messages-input");
    const writable = this.writable(peer);
    input.disabled = !writable;
    const hint = $("messages-hint");
    hint.textContent = t(!writable ? "messages.gone" : this.attaching > 0 ? "messages.sending" : "messages.keys");
    if (writable) delete hint.dataset.locked;
    else hint.dataset.locked = "";
    this.showSendState();
  }

  private item(message: MessageView, attachment: HTMLElement | null): HTMLElement {
    const note = this.liveNote(message) ?? this.callNote(message);
    const item = el("div", `messages-item ${message.from_me ? "mine" : "theirs"}`);
    item.classList.toggle("note", note !== null);
    item.dataset.message = message.id;
    item.dataset.state = message.state.kind;
    item.tabIndex = -1;
    const line = el("div", "messages-line");
    const bubble =
      note === null
        ? el("div", "messages-bubble", attachment === null ? message.text : undefined)
        : el("div", "messages-note", note);
    if (attachment !== null) {
      bubble.classList.toggle("has-image", message.attachment?.kind === "image");
      bubble.append(attachment);
      if (message.text !== "") bubble.append(el("div", "messages-text", message.text));
    }
    line.append(bubble);
    // A message not sent offers "Löschen" below it instead.
    if (message.state.kind !== "failed") {
      const remove = el("button", "messages-delete", t("messages.delete"));
      remove.type = "button";
      remove.dataset.action = "delete";
      remove.addEventListener("click", () => void this.remove(message.id));
      line.append(remove);
    }
    item.append(line);
    const meta = el("div", "messages-meta");
    if (message.state.kind === "failed") {
      meta.innerHTML = MESSAGE_ICONS.failed;
      const reason = message.state.reason === "no_recipient" ? ` · ${t("messages.failed.noRecipient")}` : "";
      meta.append(t("messages.failed") + reason);
      item.append(meta);
      const actions = el("div", "messages-actions");
      const retry = el("button", "link", t("messages.retry"));
      retry.type = "button";
      retry.dataset.action = "retry";
      retry.addEventListener("click", () => void this.retry(message.id));
      const remove = el("button", "link danger", t("messages.remove"));
      remove.type = "button";
      remove.dataset.action = "delete";
      // It never left this computer: nothing to ask.
      remove.addEventListener("click", () => void this.remove(message.id, false));
      actions.append(retry, remove);
      item.append(actions);
      return item;
    }
    if (message.state.kind === "pending") {
      meta.innerHTML = MESSAGE_ICONS.pending;
      meta.title = t("messages.pending");
    }
    // A line of its own says the time itself.
    if (note === null) meta.append(clock(message.sent_at_ms));
    if (meta.hasChildNodes()) item.append(meta);
    return item;
  }

  /** "Kim: Live-Standort gestartet · 14:30, bis 15:30"; `null` for a message that begins or ends none. */
  private liveNote(message: MessageView): string | null {
    const view = message.attachment;
    if (view?.kind !== "live") return null;
    const values = { name: message.from_me ? t("messages.me") : this.openName(), time: clock(message.sent_at_ms) };
    return view.begins ? t("live.started", { ...values, until: untilText(view.until_ms) }) : t("live.ended", values);
  }

  /** "Verpasster Anruf · 14:30"; `null` for a message that is not the line of a call. */
  private callNote(message: MessageView): string | null {
    const view = message.attachment;
    if (view?.kind !== "call") return null;
    return `${callLine(view, message.from_me, words())} · ${clock(message.sent_at_ms)}`;
  }

  private showSendState(): void {
    const input = $<HTMLTextAreaElement>("messages-input");
    $<HTMLButtonElement>("messages-send").disabled =
      this.sending > 0 || input.disabled || this.peer === null || !canSend(input.value);
    const plus = $<HTMLButtonElement>("messages-plus");
    plus.disabled = this.sending > 0 || input.disabled || this.peer === null;
    if (plus.disabled) closeMenu(plus);
  }

  /** The field grows with its text; CSS caps it at six lines. */
  private fitInput(): void {
    const input = $<HTMLTextAreaElement>("messages-input");
    input.style.height = "auto";
    input.style.height = `${input.scrollHeight + 2}px`;
  }

  // --- choosing ---------------------------------------------------------------

  private open(peer: string): void {
    this.deps.leaveMap();
    if (this.peer === peer) return;
    this.closeOpen();
    this.peer = peer;
    this.thread = [];
    this.closePick();
    const input = $<HTMLTextAreaElement>("messages-input");
    input.value = this.drafts.get(peer) ?? "";
    this.fitInput();
    this.render(true);
    void this.refresh(true).then(() => {
      if (this.peer === peer && !input.disabled) input.focus();
    });
  }

  private togglePick(): void {
    if ($("messages-pick").hidden) {
      $("messages-pick").hidden = false;
      $("messages-new").setAttribute("aria-expanded", "true");
      this.renderPick();
    } else {
      this.closePick();
    }
  }

  private closePick(): void {
    $("messages-pick").hidden = true;
    $("messages-new").setAttribute("aria-expanded", "false");
  }

  /** The people one can write to and has no conversation with yet. */
  private renderPick(): void {
    const list = $("messages-contacts");
    list.replaceChildren();
    const people = pickable(this.contacts, this.chats);
    if (people.length === 0) {
      const none = el("li", "messages-empty", t(this.contacts.some((c) => c.listed) ? "messages.allTalking" : "messages.noContacts"));
      list.append(none);
      return;
    }
    for (const person of people) {
      const row = this.row(person.name, false);
      row.dataset.contact = person.id;
      row.addEventListener("click", () => this.open(person.id));
      list.append(row);
    }
  }

  // --- actions ----------------------------------------------------------------

  /** The open conversation counts as read while it is in sight and the window in front. */
  private async markRead(): Promise<void> {
    const peer = this.peer;
    if (!this.active || this.covered || peer === null || !document.hasFocus() || document.visibilityState !== "visible") return;
    const chat = this.chats.find((c) => c.peer === peer);
    if (chat === undefined || chat.unread === 0) return;
    // Not again until the list says otherwise.
    chat.unread = 0;
    try {
      await messages.markRead(peer);
      await this.refresh();
    } catch (e) {
      this.deps.showError(e);
    }
  }

  private async send(): Promise<void> {
    const peer = this.peer;
    const input = $<HTMLTextAreaElement>("messages-input");
    if (peer === null || this.sending > 0 || input.disabled || !canSend(input.value)) return;
    await this.sendWith(peer, (text) => messages.send(peer, text), false);
  }

  // --- attachments ------------------------------------------------------------

  private togglePlus(): void {
    const plus = $("messages-plus");
    if (plus.getAttribute("aria-expanded") === "true") {
      closeMenu(plus);
      return;
    }
    const { peer } = this;
    if (peer === null) return;
    openMenu(
      plus,
      [
        { id: "image", label: t("messages.plus.image"), icon: ATTACHMENT_ICONS.image, run: () => void this.sendPicture(peer) },
        { id: "point", label: t("messages.plus.point"), icon: ATTACHMENT_ICONS.point, run: () => this.sendPoint(peer) },
        { id: "tour", label: t("messages.plus.tour"), icon: ATTACHMENT_ICONS.tour, run: () => void this.choose("tour", peer) },
        { id: "route", label: t("messages.plus.route"), icon: ATTACHMENT_ICONS.route, run: () => void this.choose("route", peer) },
      ],
      undefined,
      { id: "messages-plus-menu", fromStart: true },
    );
  }

  /** What stands in the field of `peer`, open or not. */
  private textOf(peer: string): string {
    return this.peer === peer ? $<HTMLTextAreaElement>("messages-input").value : (this.drafts.get(peer) ?? "");
  }

  private setText(peer: string, text: string): void {
    if (text === "") this.drafts.delete(peer);
    else this.drafts.set(peer, text);
    if (this.peer !== peer) return;
    $<HTMLTextAreaElement>("messages-input").value = text;
    this.fitInput();
    this.showSendState();
  }

  /**
   * Sends to `peer` what stands in the field, with `attaching` something more.
   * The text leaves the field at once, so that what is typed meanwhile stays;
   * if sending fails, it stands there again. While something else is being
   * sent, it waits for its turn.
   */
  private sendWith(peer: string, run: (text: string) => Promise<unknown>, attaching = true): Promise<void> {
    const { epoch } = this;
    const text = this.textOf(peer);
    this.deps.clearMessage();
    this.sending++;
    if (attaching) this.attaching++;
    this.setText(peer, "");
    this.render(false);
    this.sends = this.sends.then(() => this.sendNow(peer, text, run, attaching, epoch)).catch(this.deps.showError);
    return this.sends;
  }

  private async sendNow(
    peer: string,
    text: string,
    run: (text: string) => Promise<unknown>,
    attaching: boolean,
    epoch: number,
  ): Promise<void> {
    if (epoch !== this.epoch) return;
    let sent = false;
    try {
      await run(text);
      sent = true;
    } catch (e) {
      if (epoch === this.epoch) {
        this.setText(peer, textGivenBack(text, this.textOf(peer)));
        this.deps.showError(e);
      }
    }
    // Another account has its own field and its own sending.
    if (epoch !== this.epoch) return;
    this.sending--;
    if (attaching) this.attaching--;
    this.render(false);
    this.focusInput(peer);
    if (sent) await this.refresh(this.peer === peer);
  }

  /** The focus in the field, unless the user is somewhere else by now. */
  private focusInput(peer: string): void {
    const active = document.activeElement;
    const free = active === null || active === document.body || active === $("messages-plus");
    const input = $<HTMLTextAreaElement>("messages-input");
    if (this.peer === peer && this.active && !this.covered && free && !input.disabled) input.focus();
  }

  private async sendPicture(peer: string): Promise<void> {
    const { epoch } = this;
    this.deps.leaveMap();
    let path: string | null;
    try {
      path = this.autoPicture ?? (await this.deps.pickPicture());
    } catch (e) {
      this.deps.showError(e);
      return;
    }
    if (path === null || epoch !== this.epoch) return;
    const picked = path;
    await this.sendWith(peer, (text) => messages.sendPicture(peer, picked, text));
  }

  private sendPoint(peer: string): void {
    this.deps.pickPoint(
      (point) => void this.sendWith(peer, (text) => messages.sendPoint(peer, point, text)),
      () => $("messages-plus").focus(),
    );
  }

  private async choose(kind: "tour" | "route", peer: string): Promise<void> {
    const { epoch } = this;
    this.deps.leaveMap();
    let choices: Choice[];
    try {
      choices = await this.deps.choices(kind);
    } catch (e) {
      this.deps.showError(e);
      return;
    }
    // Another account, conversation or area meanwhile.
    if (epoch !== this.epoch || this.peer !== peer || !this.active || this.covered) return;
    // Something to be looked at may have been clicked while the choices were read.
    this.deps.leaveMap();
    this.chooser.open({
      kind,
      name: this.nameOf(peer),
      choices,
      text: this.textOf(peer),
      send: (id, withMedia) =>
        void this.sendWith(peer, async (text) => {
          if (kind === "route") return messages.sendRoute(peer, id, text);
          const { left_out } = await messages.sendTour(peer, id, withMedia, text);
          if (left_out === 0 || epoch !== this.epoch) return;
          this.deps.showMessage(leftOutText(left_out));
        }),
      cancelled: () => $("messages-plus").focus(),
    });
  }

  private openImage(message: MessageView): void {
    this.deps.leaveMap();
    const name = this.openName();
    const who = message.from_me ? t("messages.me") : name;
    const at = `${dayLabel(message.sent_at_ms, Date.now(), words())}, ${clock(message.sent_at_ms)}`;
    this.viewer.open(message, `${who} · ${at}`, imageLabel(message, name));
  }

  private async fetch(id: string): Promise<void> {
    try {
      await messages.fetch(id);
    } catch (e) {
      this.deps.showError(e);
    }
    await this.refresh();
  }

  private takenState(message: MessageView): { missing: number; more: boolean } {
    const view = message.attachment;
    if (view?.kind !== "tour" || view.taken === null) return { missing: 0, more: false };
    return takenState(view);
  }

  /** "Übernehmen" and "Ergänzen", also from the preview. */
  async takeOver(message: MessageView): Promise<void> {
    if (this.taking.has(message.id)) return;
    const { epoch } = this;
    this.taking.add(message.id);
    this.deps.clearMessage();
    try {
      const taken = await messages.takeOver(message.id);
      if (epoch !== this.epoch) return;
      this.deps.takenOver(taken.kind, taken.item);
      // "Ergänzen" is offered only while the core says parts can be added; if none was after all, say so.
      const more = message.attachment?.kind === "tour" && message.attachment.taken !== null;
      if (more && taken.added === 0) this.deps.showMessage(t("messages.takeMore.nothing"));
    } catch (e) {
      if (epoch === this.epoch) this.deps.showError(e);
    } finally {
      if (epoch === this.epoch) this.taking.delete(message.id);
    }
    if (epoch === this.epoch) await this.refresh();
  }

  private async ask(text: string): Promise<boolean> {
    return this.autoConfirm ? this.autoConfirm(text) : this.deps.confirm(text);
  }

  private async remove(id: string, ask = true): Promise<void> {
    if (ask && !(await this.ask(t("messages.delete.confirm")))) return;
    try {
      await messages.delete(id);
    } catch (e) {
      this.deps.showError(e);
    }
    await this.refresh();
  }

  private async retry(id: string): Promise<void> {
    try {
      await messages.retry(id);
    } catch (e) {
      this.deps.showError(e);
    }
    await this.refresh(true);
  }

  private async clear(): Promise<void> {
    const peer = this.peer;
    if (peer === null || !(await this.ask(t("messages.clear.confirm")))) return;
    try {
      await messages.clear(peer);
    } catch (e) {
      this.deps.showError(e);
    }
    await this.refresh();
  }
}
