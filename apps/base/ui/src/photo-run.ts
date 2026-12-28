// The one run that labels photos in the background, as the page knows it.
// Without the DOM and without run-time imports, so `node --test` can load it.

import type { LabelProgress, LabelScope, LabelState, LibraryLabelState } from "./api";

export interface RunCore {
  start(scope: LabelScope): Promise<void>;
  stop(): Promise<void>;
  /** `null`: the photos of all tours. */
  state(tours: string[] | null): Promise<LabelState>;
  /** Of all photos, in tours and folders. */
  library(): Promise<LibraryLabelState>;
}

/** Somebody who shows the run. */
export interface RunView {
  /** Only how far the run is changed. */
  draw(): void;
  /** There may be new labels, or the run may be over: read the state again (`LabelRun.look`). */
  look(): void;
}

/** What any state tells of the run. */
type RunState = Pick<LabelState, "running" | "problem">;

/** How long after an event the state is read again: it reads all labels, so not for each event. */
const LOOK_MS = 2000;

export class LabelRun {
  /** How far the run is, `null` without one or while that is not known yet. */
  running: LabelProgress | null = null;
  private ended: string | null = null;
  /** Why the last start was refused; the state does not know all reasons. */
  private refused: string | null = null;
  private starting = false;
  /** Stopped here: events that come after that are older. */
  private stopped = false;
  /** Problems that are solved: the state keeps the last one until the next run. */
  private gone: readonly string[] = [];
  /** The tours the run was asked for on this page; with `all`, all but `missed`. */
  private covered = new Set<string>();
  private all = false;
  /** With `all`, also the photo folders. */
  private folders = false;
  private missed = new Set<string>();
  /** How many photos there were in tours and folders when that was read last. */
  private inLibrary = 0;
  private readonly views: RunView[] = [];
  private timer: ReturnType<typeof setTimeout> | undefined;
  /** Counts the events. */
  private steps = 0;
  /** Counts the starts and stops: an answer to an older one says nothing any more. */
  private turns = 0;
  /** Counts the accounts. */
  private accounts = 0;
  private readonly core: RunCore;
  private readonly lookMs: number;

  constructor(core: RunCore, lookMs = LOOK_MS) {
    this.core = core;
    this.lookMs = lookMs;
  }

  follow(view: RunView): void {
    this.views.push(view);
  }

  /** There is a run, or one is about to begin. */
  busy(): boolean {
    return this.starting || this.running !== null;
  }

  /** A code: why the last run ended early or did not begin. */
  get problem(): string | null {
    const problem = this.busy() ? null : (this.ended ?? this.refused);
    return problem !== null && this.gone.includes(problem) ? null : problem;
  }

  /** Whether the run is known to do all photos of these tours; one that began by itself is not. */
  covers(tours: LabelScope): boolean {
    if (tours === "library") return this.folders && this.covers(null);
    if (tours === null) return this.all && this.missed.size === 0;
    return tours.every((tour) => this.covered.has(tour) || (this.all && !this.missed.has(tour)));
  }

  /** These tours, or any, have other photos now: the run does not know them. */
  photosChanged(tours: string[] | null): void {
    if (tours === null) {
      this.uncover();
      return;
    }
    for (const tour of tours) {
      this.covered.delete(tour);
      if (this.all) this.missed.add(tour);
    }
  }

  /** These problems are no more, though no run has shown it yet. */
  solved(problems: readonly string[]): void {
    this.gone = problems;
    this.draw();
  }

  private uncover(): void {
    this.all = this.folders = false;
    this.covered.clear();
    this.missed.clear();
  }

  /** `photos:labels`. That the run is over only the state tells: the same photo can be told twice, and after the last one others can join. */
  told(progress: LabelProgress): void {
    this.steps++;
    this.gone = [];
    if (!this.stopped) {
      this.running = progress;
      this.draw();
    }
    if (progress.done >= progress.total) this.lookNow();
    else this.timer ??= setTimeout(() => this.lookNow(), this.lookMs);
  }

  /** Labels the photos of these tours, or adds them to the run there is. Why that fails is the `problem`. */
  async start(tours: LabelScope): Promise<void> {
    if (this.starting && this.covers(tours)) return;
    const { accounts } = this;
    const turn = ++this.turns;
    this.starting = true;
    this.stopped = false;
    this.ended = this.refused = null;
    this.gone = [];
    if (tours === null || tours === "library") {
      this.all = true;
      if (tours === "library") this.folders = true;
      this.missed.clear();
    } else for (const tour of tours) this.covered.add(tour);
    this.draw();
    let refused: string | null = null;
    try {
      await this.core.start(tours);
    } catch (e) {
      refused = codeOf(e);
    }
    if (accounts !== this.accounts || turn !== this.turns) return;
    this.refused = refused;
    // Until the state is read it counts as starting, so that nothing flickers.
    const read = async (): Promise<RunState> => {
      if (tours !== "library") return this.core.state(tours);
      const state = await this.core.library();
      if (accounts === this.accounts) this.inLibrary = state.all;
      return state;
    };
    await read().then((state) => {
      if (accounts === this.accounts && turn === this.turns) this.take(state);
    }, () => undefined);
    if (accounts !== this.accounts || turn !== this.turns) return;
    this.starting = false;
    this.lookNow();
  }

  async stop(): Promise<void> {
    const { accounts } = this;
    await this.core.stop();
    if (accounts !== this.accounts) return;
    this.turns++;
    this.starting = false;
    this.stopped = true;
    this.running = null;
    this.uncover();
    this.lookNow();
  }

  /** The state of the labels of these tours, or of all; `null`: another account is open by now. */
  look(tours: string[] | null): Promise<LabelState | null> {
    return this.read(() => this.core.state(tours));
  }

  /** The state of the labels of all photos, in tours and folders; `null` as for `look`. */
  async lookLibrary(): Promise<LibraryLabelState | null> {
    const { turns } = this;
    const state = await this.read(() => this.core.library());
    // A start or stop meanwhile knows more.
    if (state === null || turns !== this.turns) return state;
    // The run took on those there were.
    if (this.busy() && this.inLibrary > 0 && state.all > this.inLibrary) this.photosChanged(null);
    this.inLibrary = state.all;
    return state;
  }

  private async read<S extends RunState>(ask: () => Promise<S>): Promise<S | null> {
    const { accounts, steps, turns } = this;
    const state = await ask();
    if (accounts !== this.accounts) return null;
    // Else what was told meanwhile is newer, and a later look follows.
    if (steps === this.steps && turns === this.turns) this.take(state);
    return state;
  }

  /** Another account is open, or none. */
  reset(): void {
    this.accounts++;
    this.turns++;
    clearTimeout(this.timer);
    this.timer = undefined;
    this.inLibrary = 0;
    this.starting = this.stopped = false;
    this.running = this.ended = this.refused = null;
    this.gone = [];
    this.uncover();
    this.draw();
    this.lookNow();
  }

  private take({ running, problem }: RunState): void {
    this.running = running;
    this.ended = problem;
    if (running !== null) {
      this.stopped = false;
      this.gone = [];
    } else if (!this.starting) this.uncover();
  }

  private draw(): void {
    for (const view of this.views) view.draw();
  }

  private lookNow(): void {
    clearTimeout(this.timer);
    this.timer = undefined;
    for (const view of this.views) view.look();
  }
}

function codeOf(e: unknown): string {
  const code = typeof e === "object" && e !== null ? (e as { code?: unknown }).code : null;
  return typeof code === "string" ? code : "unknown";
}
