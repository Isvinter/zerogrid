/**
 * The area "Nachrichten": the conversations in the sidebar, the open one in
 * place of the map. Like "Ausrüstung", the page keeps no copy that it updates
 * by itself: after sending, deleting and every round of the synchronisation
 * that took messages it reads the core again and draws from that. What is
 * typed stays; message texts are only ever set as text.
 */
import { isCommandError, messages, type ChatSummary, type Contact, type MessageView } from "./api";
import { currentLocale, t } from "./i18n";
import { MESSAGE_ICONS } from "./icons";
import { badge, canSend, groupByDay, pickable, preview, dayLabel, toNotify, type Words } from "./messages-logic";

const $ = <T extends HTMLElement>(id: string): T => document.getElementById(id) as T;

/** Closer to the end than this counts as standing at the end. */
const END_SLACK_PX = 24;

function words(): Words {
  return {
    today: t("messages.today"),
    yesterday: t("messages.yesterday"),
    you: t("messages.you"),
    locale: currentLocale(),
    attachments: {
      image: t("messages.attachment.image"),
      point: t("messages.attachment.point"),
      route: t("messages.attachment.route"),
      tour: t("messages.attachment.tour"),
      unknown: t("messages.attachment.unknown"),
    },
    photos: { one: t("messages.photo"), other: t("messages.photos") },
    notes: { one: t("messages.note"), other: t("messages.notes") },
  };
}

function clock(ms: number): string {
  return new Date(ms).toLocaleTimeString(currentLocale(), { hour: "2-digit", minute: "2-digit" });
}

/** The time of a conversation in the list: the clock today, else "Gestern" or the date. */
function when(ms: number, now: number): string {
  const label = dayLabel(ms, now, words());
  return label === t("messages.today") ? clock(ms) : label;
}

function initial(name: string): string {
  return Array.from(name.trim())[0]?.toLocaleUpperCase() ?? "?";
}

function el<K extends keyof HTMLElementTagNameMap>(tag: K, className = "", text?: string): HTMLElementTagNameMap[K] {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined) node.textContent = text;
  return node;
}

export class MessagesView {
  private active = false;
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
  private sending = false;
  /** Answers the questions before deleting in place of the dialog (self-tests). */
  autoConfirm: ((question: string) => boolean) | null = null;

  constructor(
    private readonly deps: {
      showError(error: unknown): void;
      confirm(text: string): Promise<boolean>;
      /** The counter on the rail button; "" hides it. */
      setCount(text: string): void;
      /** A notice of the system while the window is not in front. */
      notify(title: string, body: string): void;
    },
  ) {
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

  /** Loads when it comes into sight; out of sight, the picker closes. */
  setActive(active: boolean): void {
    this.active = active;
    $("messages-pane").hidden = !active;
    if (active) void this.refresh();
    else this.closePick();
  }

  /** Whose messages are shown changed: selection, drafts and lists go. Call `refresh` after it. */
  reset(signedIn: boolean): void {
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
      for (const chat of due) this.deps.notify(this.nameOf(chat.peer), preview(chat, words()));
      void this.markRead();
    } catch (e) {
      if (number !== this.loads) return;
      if (isCommandError(e) && e.code === "not_signed_in") {
        this.signedIn = false;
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
    if (!open || this.peer === null) return;
    const peer = this.peer;
    const name = this.nameOf(peer);
    $("messages-initial").textContent = initial(name);
    $("messages-name").textContent = name;
    $<HTMLButtonElement>("messages-clear").disabled = this.thread.length === 0;

    const box = $("messages-thread");
    const atEnd = box.scrollHeight - box.scrollTop - box.clientHeight < END_SLACK_PX;
    const kept = box.scrollTop;
    const inner = el("div", "messages-thread-inner");
    for (const group of groupByDay(this.thread, Date.now(), words())) {
      inner.append(el("div", "messages-day", group.label));
      for (const message of group.messages) inner.append(this.item(message));
    }
    box.replaceChildren(inner);
    box.scrollTop = toEnd || atEnd ? box.scrollHeight : kept;

    const input = $<HTMLTextAreaElement>("messages-input");
    const writable = this.writable(peer);
    input.disabled = !writable;
    const hint = $("messages-hint");
    hint.textContent = writable ? t("messages.keys") : t("messages.gone");
    if (writable) delete hint.dataset.locked;
    else hint.dataset.locked = "";
    this.showSendState();
  }

  private item(message: MessageView): HTMLElement {
    const item = el("div", `messages-item ${message.from_me ? "mine" : "theirs"}`);
    item.dataset.message = message.id;
    item.dataset.state = message.state.kind;
    item.tabIndex = -1;
    const line = el("div", "messages-line");
    line.append(el("div", "messages-bubble", message.text));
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
    meta.append(clock(message.sent_at_ms));
    item.append(meta);
    return item;
  }

  private showSendState(): void {
    const input = $<HTMLTextAreaElement>("messages-input");
    $<HTMLButtonElement>("messages-send").disabled =
      this.sending || input.disabled || this.peer === null || !canSend(input.value);
  }

  /** The field grows with its text; CSS caps it at six lines. */
  private fitInput(): void {
    const input = $<HTMLTextAreaElement>("messages-input");
    input.style.height = "auto";
    input.style.height = `${input.scrollHeight + 2}px`;
  }

  // --- choosing ---------------------------------------------------------------

  private open(peer: string): void {
    if (this.peer === peer) return;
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
    if (!this.active || peer === null || !document.hasFocus() || document.visibilityState !== "visible") return;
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
    const text = input.value;
    if (peer === null || this.sending || input.disabled || !canSend(text)) return;
    this.sending = true;
    this.showSendState();
    try {
      await messages.send(peer, text);
      if (this.peer === peer) {
        input.value = "";
        this.fitInput();
      }
      this.drafts.delete(peer);
      await this.refresh(true);
    } catch (e) {
      this.deps.showError(e);
    } finally {
      this.sending = false;
      this.showSendState();
    }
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
