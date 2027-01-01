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
}

/** The text the work has there; `null`: there is none of this key. */
type Read<K extends string> = (at: number, key: K) => string | null;

export interface DraftsHost<K extends string> {
  /** Resolves to whether that changed the work. */
  store(at: number, key: K, text: string): Promise<boolean>;
  /** What a field has to show may be another text now. */
  changed(): void;
}

const isTyped = ({ text, stored }: Draft<string>): boolean => text !== stored;

export class PageDrafts<K extends string> {
  private drafts: Draft<K>[] = [];
  private read: Read<K> = () => null;
  /** Is over when no text is on its way any more. */
  private storing: Promise<unknown> = Promise.resolve();
  private readonly keys: readonly K[];
  private readonly host: DraftsHost<K>;

  /** `keys`: in the order in which the texts are stored. */
  // Spelled out: `node --test` knows no parameter properties.
  constructor(keys: readonly K[], host: DraftsHost<K>) {
    this.keys = keys;
    this.host = host;
  }

  /** The work as it is now; what is being typed stays. */
  show(read: Read<K>): void {
    this.read = read;
  }

  /** What a field has to show; `null`: the page has none. */
  text(at: number, key: K): string | null {
    return this.find(at, key)?.text ?? this.read(at, key);
  }

  /** The field has this now. */
  type(at: number, key: K, text: string): void {
    let draft = this.find(at, key);
    if (draft === undefined) {
      const stored = this.read(at, key);
      if (stored === null || stored === text) return;
      this.drafts.push((draft = { at, key, text, stored, waiting: 0 }));
    }
    draft.text = text;
    this.tidy();
  }

  /** Stores what was typed. */
  commit(): void {
    for (const draft of this.typed()) {
      draft.text = draft.stored = draft.text.trim();
      this.storing = Promise.allSettled([this.storing, this.store(draft)]);
    }
    this.host.changed();
  }

  /** Waits for what is on its way: the text that is not stored then, if there is one. */
  async unstored(): Promise<K | null> {
    await this.storing;
    return this.typed()[0]?.key ?? null;
  }

  /** The pages are others after a change, and this is the work then. `pageAfter` `null`: the page is gone, and its texts with it. */
  follow(pageAfter: (at: number) => number | null, read: Read<K>): void {
    this.read = read;
    this.drafts = this.drafts.flatMap((draft) => {
      const at = pageAfter(draft.at);
      // The same one: what is on its way finds it again.
      return at === null ? [] : [Object.assign(draft, { at })];
    });
  }

  /** Nothing of the work stays. */
  forget(): void {
    this.drafts = [];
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

  private async store(draft: Draft<K>): Promise<void> {
    draft.waiting++;
    const changed = await this.host.store(draft.at, draft.key, draft.text);
    draft.waiting--;
    // A newer text is on its way.
    if (draft.waiting > 0) return;
    // If it could not be stored the field keeps it, and it is tried again when that is left the next time.
    if (!changed || isTyped(draft)) draft.stored = this.read(draft.at, draft.key) ?? draft.text;
    this.tidy();
    this.host.changed();
  }
}
