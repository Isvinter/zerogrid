// The one run that labels photos in the background, as the page knows it.
// Without the DOM and without run-time imports, so `node --test` can load it.

import type { LabelProgress, LabelState } from "./api";

export interface RunCore {
  /** `null`: the photos of all tours. */
  start(tours: string[] | null): Promise<void>;
  stop(): Promise<void>;
  state(tours: string[] | null): Promise<LabelState>;
}

/** Somebody who shows the run. */
export interface RunView {
  /** Only how far the run is changed. */
  draw(): void;
  /** There may be new labels, or the run may be over: read the state again (`LabelRun.look`). */
  look(): void;
}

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
  /** The tours the run was asked for on this page. */
  private covered: Set<string> | "all" = new Set();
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
    return this.busy() ? null : (this.ended ?? this.refused);
  }

  /** Whether the run is known to do all photos of these tours; one that began by itself is not. */
  covers(tours: string[] | null): boolean {
    const { covered } = this;
    return covered === "all" || (tours !== null && tours.every((tour) => covered.has(tour)));
  }

  /** `photos:labels`. The last one comes when the run is over, which only the state tells. */
  told(progress: LabelProgress): void {
    this.steps++;
    if (!this.stopped) this.running = progress;
    this.draw();
    if (progress.done >= progress.total) this.lookNow();
    else this.timer ??= setTimeout(() => this.lookNow(), this.lookMs);
  }

  /** Labels the photos of these tours, or adds them to the run there is. Why that fails is the `problem`. */
  async start(tours: string[] | null): Promise<void> {
    if (this.starting) return;
    const { accounts } = this;
    const turn = ++this.turns;
    this.starting = true;
    this.stopped = false;
    this.ended = this.refused = null;
    if (tours === null) this.covered = "all";
    else if (this.covered !== "all") for (const tour of tours) this.covered.add(tour);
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
    await this.core.state(tours).then((state) => {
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
    this.covered = new Set();
    this.lookNow();
  }

  /** The state of the labels of these tours, or of all; `null`: another account is open by now. */
  async look(tours: string[] | null): Promise<LabelState | null> {
    const { accounts, steps, turns } = this;
    const state = await this.core.state(tours);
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
    this.starting = this.stopped = false;
    this.running = this.ended = this.refused = null;
    this.covered = new Set();
    this.draw();
    this.lookNow();
  }

  private take({ running, problem }: LabelState): void {
    this.running = running;
    this.ended = problem;
    if (running !== null) this.stopped = false;
    else if (!this.starting) this.covered = new Set();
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
