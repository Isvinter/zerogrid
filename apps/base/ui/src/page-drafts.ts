// The texts that are typed beside the pages of a calendar or a review, until they are
// stored. Without the DOM and without run-time imports, so `node --test` can load it.

/** A text that was typed and is not stored, or is on its way. It goes with its page, whichever is in sight. */
interface Draft<K extends string> {
  at: number;
  key: K;
  /** As its field has it. */
  text: string;
  /** What the field had when the typing began, or what was sent last: anything else was typed since. */
  stored: string;
  /** How often it is on its way to the core: until it is there the work has an older one. */
  waiting: number;
  /** This text could not be stored. */
  failed: boolean;
}

/** The text the work has there; `null`: there is none of this key. */
type Read<K extends string> = (at: number, key: K) => string | null;

/** One field serves the texts of its key on all pages. */
export interface DraftsHost<K extends string> {
  /** Resolves to whether that changed the work. */
  store(at: number, key: K, text: string): Promise<boolean>;
  /** The field is to have this text. */
  fill(key: K, text: string): void;
  /** Takes the focus from a field that has it, as a click beside it does. */
  letGo(): void;
}

const isTyped = ({ text, stored }: Draft<string>): boolean => text !== stored;

export class PageDrafts<K extends string> {
  private drafts: Draft<K>[] = [];
  /** The page whose texts the fields have; `null`: none, or it is gone. */
  private at: number | null = null;
  private read: Read<K> = () => null;
  /** Is over when no text is on its way any more. */
  private storing: Promise<unknown> = Promise.resolve();
  /** Something was stored since a text could not be: it may be possible again. */
  private works = false;
  private readonly keys: readonly K[];
  private readonly host: DraftsHost<K>;

  /** `keys`: in the order in which the texts are stored. */
  // Spelled out: `node --test` knows no parameter properties.
  constructor(keys: readonly K[], host: DraftsHost<K>) {
    this.keys = keys;
    this.host = host;
  }

  /**
   * The work as it is now, and the page in sight; what is being typed stays. `turned`: by
   * the user. Who is led there by a change is about to take that back, not a text that
   * could not be stored before.
   */
  show(at: number, read: Read<K>, turned: boolean): void {
    const other = at !== this.at;
    // Who types on would do so in the text of the page that comes now.
    if (other) this.host.letGo();
    this.at = at;
    this.read = read;
    if (other) this.commit(!turned ? null : this.works ? "all" : "page");
    else this.fill();
  }

  /** What a field has to show; `null`: the page in sight has no such text. */
  text(key: K): string | null {
    return this.at === null ? null : (this.find(this.at, key)?.text ?? this.read(this.at, key));
  }

  /** The field has this now. */
  type(key: K, text: string): void {
    if (this.at === null) return;
    let draft = this.find(this.at, key);
    if (draft === undefined) {
      const stored = this.read(this.at, key);
      if (stored === null || stored === text) return;
      this.drafts.push((draft = { at: this.at, key, text, stored, waiting: 0, failed: false }));
    }
    draft.text = text;
    draft.failed = false;
    this.tidy();
  }

  /** The field gets this, which is stored: in place of what was typed there, also of what could not be stored. */
  put(key: K, text: string): void {
    this.type(key, text);
    this.commit();
  }

  /**
   * Stores what was typed. What could not be stored before is not sent each time, as
   * every fault is told and an undo would be meant for it: only with `again`, then
   * that of the page in sight or all of it. So does turning to another page, with all of
   * it once anything else could be stored.
   */
  commit(again: "page" | "all" | null = null): void {
    for (const draft of this.drafts) if (again === "all" || (again === "page" && draft.at === this.at)) draft.failed = false;
    for (const draft of this.typed()) {
      if (draft.failed) continue;
      draft.text = draft.stored = draft.text.trim();
      this.storing = Promise.allSettled([this.storing, this.store(draft)]);
    }
    this.fill();
  }

  /** Waits for what is on its way: the text that is not stored then, if there is one. */
  async unstored(): Promise<{ at: number; key: K } | null> {
    await this.storing;
    const [draft] = this.typed();
    return draft === undefined ? null : { at: draft.at, key: draft.key };
  }

  /** The pages are others after a change, and this is the work then. `pageAfter` `null`: the page is gone, and its texts with it. */
  follow(pageAfter: (at: number) => number | null, read: Read<K>): void {
    this.works = true;
    this.read = read;
    this.at = this.at === null ? null : pageAfter(this.at);
    this.drafts = this.drafts.flatMap((draft) => {
      const at = pageAfter(draft.at);
      // The same one: what is on its way finds it again.
      return at === null ? [] : [Object.assign(draft, { at })];
    });
  }

  /** Nothing of the work stays. */
  forget(): void {
    this.drafts = [];
    this.at = null;
    this.read = () => null;
  }

  private find(at: number, key: K): Draft<K> | undefined {
    return this.drafts.find((draft) => draft.at === at && draft.key === key);
  }

  private typed(): Draft<K>[] {
    return this.keys.flatMap((key) => this.drafts.filter((draft) => draft.key === key && isTyped(draft)));
  }

  private tidy(): void {
    this.drafts = this.drafts.filter((draft) => draft.waiting > 0 || isTyped(draft));
  }

  private fill(): void {
    for (const key of this.keys) {
      const text = this.text(key);
      if (text !== null) this.host.fill(key, text);
    }
  }

  private async store(draft: Draft<K>): Promise<void> {
    draft.waiting++;
    const changed = await this.host.store(draft.at, draft.key, draft.text);
    draft.waiting--;
    // A newer text is on its way.
    if (draft.waiting > 0) return;
    const isNewer = isTyped(draft);
    // If it could not be stored the field keeps it, see `commit`.
    if (!changed || isNewer) draft.stored = this.read(draft.at, draft.key) ?? draft.text;
    draft.failed = !changed && !isNewer;
    if (!changed) this.works = false;
    this.tidy();
    this.fill();
  }
}
