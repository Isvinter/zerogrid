/**
 * The messages of the open conversation. What did not change stays as it is
 * when the list is drawn again (pictures stay loaded, the focus stays), and
 * what one reads stays where it is. Also while the conversation is out of
 * sight: it comes back at the same place.
 */
import type { MessageView } from "./api";
import { el, words } from "./message-attachment";
import { groupByDay } from "./messages-logic";

/** Closer to the end than this counts as standing at the end. */
const END_SLACK_PX = 24;

/** Where one reads: at the end, or the messages in sight and how far below the top each begins. */
type Place = { end: true } | { end: false; top: number; inSight: [string, number][] };

interface Entry {
  node: HTMLElement;
  attachment: HTMLElement | null;
  /** What was drawn; the same again needs no drawing. */
  drawn: string;
  drawnAttachment: string;
}

export interface ThreadParts {
  /** The entry of a message around its attachment. */
  item(message: MessageView, attachment: HTMLElement | null): HTMLElement;
  attachment(message: MessageView): HTMLElement | null;
  /** What the attachment shows besides the message itself. */
  about(message: MessageView): unknown;
}

export class MessagesThread {
  private readonly inner = el("div", "messages-thread-inner");
  private entries = new Map<string, Entry>();
  private days = new Map<string, HTMLElement>();
  /** The place while the conversation is out of sight. */
  private kept: Place | null = null;

  constructor(
    private readonly box: HTMLElement,
    private readonly parts: ThreadParts,
  ) {
    box.replaceChildren(this.inner);
  }

  draw(thread: MessageView[], toEnd: boolean): void {
    const place: Place = toEnd ? { end: true } : this.place();
    const focus = this.focused();
    const entries = new Map<string, Entry>();
    const days = new Map<string, HTMLElement>();
    const wanted: HTMLElement[] = [];
    for (const group of groupByDay(thread, Date.now(), words())) {
      const key = `${group.label} ${group.messages[0]!.id}`;
      const day = this.days.get(key) ?? el("div", "messages-day", group.label);
      days.set(key, day);
      wanted.push(day);
      for (const message of group.messages) {
        const entry = this.entry(message);
        entries.set(message.id, entry);
        wanted.push(entry.node);
      }
    }
    this.entries = entries;
    this.days = days;
    const stays = new Set<Element>(wanted);
    for (const child of [...this.inner.children]) if (!stays.has(child)) child.remove();
    wanted.forEach((node, i) => {
      if (this.inner.children[i] !== node) this.inner.insertBefore(node, this.inner.children[i] ?? null);
    });
    this.giveFocusBack(focus);
    if (this.inSight()) this.goTo(place);
    else this.kept = place;
  }

  /** The conversation is about to go out of sight. */
  leave(): void {
    if (this.inSight()) this.kept = this.place();
  }

  /** It is in sight again. */
  comeBack(): void {
    if (this.kept === null || !this.inSight()) return;
    this.goTo(this.kept);
    this.kept = null;
  }

  /** The focus on the first of these buttons a message has, or on the message itself. */
  focus(id: string, ...actions: string[]): void {
    const node = this.entries.get(id)?.node;
    if (!node) return;
    // "Übernehmen" may have become "Öffnen".
    for (const action of [...actions, "reveal"]) {
      const button = node.querySelector<HTMLElement>(`[data-action="${CSS.escape(action)}"]:not(:disabled)`);
      if (button) return button.focus({ preventScroll: true });
    }
    node.focus({ preventScroll: true });
  }

  private entry(message: MessageView): Entry {
    const before = this.entries.get(message.id);
    const drawnAttachment = JSON.stringify([message.attachment, this.parts.about(message)]);
    const drawn = JSON.stringify(message) + drawnAttachment;
    if (before?.drawn === drawn) return before;
    // A picture that only went out of "pending" stays loaded.
    const same = before !== undefined && before.drawnAttachment === drawnAttachment;
    const attachment = same ? before.attachment : this.parts.attachment(message);
    return { node: this.parts.item(message, attachment), attachment, drawn, drawnAttachment };
  }

  // --- the focus ----------------------------------------------------------------

  private focused(): { node: HTMLElement; id: string; action: string } | null {
    const node = document.activeElement;
    if (!(node instanceof HTMLElement) || !this.inner.contains(node)) return null;
    const id = node.closest<HTMLElement>("[data-message]")?.dataset.message ?? "";
    return { node, id, action: node.dataset.action ?? "" };
  }

  private giveFocusBack(focus: ReturnType<MessagesThread["focused"]>): void {
    if (focus === null || (document.activeElement === focus.node && focus.node.isConnected)) return;
    if (focus.node.isConnected) focus.node.focus({ preventScroll: true });
    else if (this.entries.has(focus.id)) this.focus(focus.id, focus.action);
    else this.box.focus({ preventScroll: true });
  }

  // --- the place ----------------------------------------------------------------

  private inSight(): boolean {
    return this.box.clientHeight > 0;
  }

  private place(): Place {
    const { box } = this;
    if (!this.inSight()) return this.kept ?? { end: true };
    if (box.scrollHeight - box.scrollTop - box.clientHeight < END_SLACK_PX) return { end: true };
    const { top, bottom } = box.getBoundingClientRect();
    const inSight: [string, number][] = [];
    for (const [id, { node }] of this.entries) {
      const rect = node.getBoundingClientRect();
      if (rect.top > bottom) break;
      if (rect.bottom > top) inSight.push([id, rect.top - top]);
    }
    return { end: false, top: box.scrollTop, inSight };
  }

  private goTo(place: Place): void {
    const { box } = this;
    if (place.end) {
      box.scrollTop = box.scrollHeight;
      return;
    }
    // The first of them that is still there.
    for (const [id, offset] of place.inSight) {
      const node = this.entries.get(id)?.node;
      if (!node) continue;
      box.scrollTop += node.getBoundingClientRect().top - box.getBoundingClientRect().top - offset;
      return;
    }
    box.scrollTop = place.top;
  }
}
