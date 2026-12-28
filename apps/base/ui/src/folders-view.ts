/**
 * "Einstellungen → Fotoordner": the folders whose photos Base knows, one card
 * each. They are read in the background; the cards are updated in place, so
 * that the focus and what is marked stay.
 */
import { photoFolders, type FolderTold, type PhotoFolder } from "./api";
import {
  factsLine, FolderList, leftOutLine, missingLine, problemLine, readingLine, removeQuestion, rowLine, shortPath, speakWith, spoken,
  tidied, tidyQuestion, type FoldersSeen,
} from "./folders-logic";
import { button, make } from "./gear-form";
import { currentLocale, t } from "./i18n";

speakWith(t, currentLocale);

/** About two lines of a card in the narrowest sidebar. */
const PATH_CHARS = 48;

export interface FoldersHost {
  showError(e: unknown): void;
  showMessage(text: string): void;
  clearMessage(): void;
  confirm(text: string): Promise<boolean>;
  /** The dialog for a folder; `null`: none was chosen. */
  chooseFolder(): Promise<string | null>;
  /** The state in a few words, for the row "Fotoordner". */
  stateChanged(text: string): void;
}

const $ = <T extends HTMLElement>(id: string): T => document.getElementById(id) as T;

export class FoldersPage {
  private readonly adder = $<HTMLButtonElement>("folders-add");
  private readonly failed = $("folders-failed");
  private readonly cards = $("folders-list");
  private readonly live = $("folders-live");
  private readonly known = new Map<string, FolderCard>();
  private readonly list = new FolderList(photoFolders.list, () => this.draw());
  private active: "page" | "row" | null = null;
  /** What was last in sight. */
  private seen: FoldersSeen | null = null;
  /** One thing at a time: a second click while a dialog opens does nothing. */
  private acting = false;

  constructor(private readonly host: FoldersHost) {
    this.adder.addEventListener("click", () => void this.add());
  }

  /** The page came into sight, or only its row in "Einstellungen", or neither is there. */
  setActive(active: "page" | "row" | null): void {
    // What went on out of sight is not said.
    if (active !== this.active) this.seen = null;
    this.active = active;
    if (active !== null) void this.list.refresh();
  }

  /** `library:reading`. */
  told(told: FolderTold): void {
    // How far it is matters only in sight; that it is over always, for its problem.
    if (this.active !== null || "over" in told) this.list.told(told);
  }

  /** Another account is open, or none: nothing of the last one stays. */
  reset(): void {
    this.seen = null;
    this.list.reset();
    if (this.active !== null) void this.list.refresh();
  }

  /** Asks for a folder and adds it. */
  add(): Promise<void> {
    return this.act(async () => {
      const path = await this.host.chooseFolder();
      if (path === null) return;
      const id = await photoFolders.add(path);
      await this.list.refresh();
      this.known.get(id)?.el.scrollIntoView({ block: "nearest" });
    });
  }

  private act(run: () => Promise<void>): Promise<void> {
    if (this.acting) return Promise.resolve();
    this.acting = true;
    this.host.clearMessage();
    return run()
      .catch((e: unknown) => {
        this.host.showError(e);
        showMessageLine();
        // The folder may be gone, or be read by now.
        void this.list.refresh();
      })
      .finally(() => (this.acting = false));
  }

  private readonly actions: CardActions = {
    read: ({ id }) =>
      void this.act(async () => {
        await photoFolders.read(id);
        await this.list.refresh();
      }),
    stop: () => void photoFolders.stop().catch((e: unknown) => this.host.showError(e)),
    move: ({ id }) =>
      void this.act(async () => {
        const path = await this.host.chooseFolder();
        if (path === null) return;
        await photoFolders.move(id, path);
        await this.list.refresh();
      }),
    remove: (folder) =>
      void this.act(async () => {
        if (!(await this.host.confirm(removeQuestion(folder)))) return;
        await photoFolders.remove(folder.id);
        await this.list.refresh();
      }),
    tidy: () =>
      void this.act(async () => {
        const question = tidyQuestion(this.list.folders ?? [], await photoFolders.tidyCount());
        if (question !== null && !(await this.host.confirm(question))) return;
        const gone = question === null ? 0 : await photoFolders.tidy();
        await this.list.refresh();
        this.host.showMessage(tidied(gone));
        showMessageLine();
      }),
  };

  private draw(): void {
    const { folders, failed, problems, over } = this.list;
    this.failed.hidden = failed === null;
    this.failed.textContent = failed === null ? "" : problemLine(failed, "folders.problem.list");
    this.adder.hidden = failed !== null;
    this.host.stateChanged(folders === null || failed !== null ? "" : rowLine(folders));
    this.drawCards(folders ?? [], problems);
    if (this.active !== "page" || folders === null || failed !== null) return;
    // Progress changes the folders in place.
    const now = { folders: structuredClone(folders), problems, over };
    const said = spoken(this.seen, now);
    this.seen = now;
    // The same words again are said only if something is new.
    if (said) this.live.textContent = said === this.live.textContent ? `${said}\u00a0` : said;
  }

  private drawCards(folders: PhotoFolder[], problems: Record<string, string>): void {
    const focused = this.cards.contains(document.activeElement);
    for (const [id, card] of this.known) {
      if (folders.some((folder) => folder.id === id)) continue;
      card.el.remove();
      this.known.delete(id);
    }
    const several = folders.filter(({ reading }) => reading !== null).length > 1;
    const now = Date.now();
    for (const folder of folders) {
      let card = this.known.get(folder.id);
      if (card === undefined) {
        card = new FolderCard(folder, this.actions);
        this.known.set(folder.id, card);
        // New ones are the last.
        this.cards.append(card.el);
      }
      card.show(folder, problems[folder.id] ?? null, several, now);
    }
    this.cards.hidden = folders.length === 0;
    // Its card went.
    if (focused && !this.cards.contains(document.activeElement)) this.adder.focus({ preventScroll: true });
  }
}

interface CardActions {
  read(folder: PhotoFolder): void;
  stop(): void;
  move(folder: PhotoFolder): void;
  remove(folder: PhotoFolder): void;
  tidy(): void;
}

class FolderCard {
  readonly el = make("li", "zg-card folder-card");
  private readonly path = make("h2", "zg-card-title");
  private readonly facts = make("p", "zg-card-text");
  private readonly away = make("p", "zg-status", t("folders.away"));
  private readonly problem = make("p", "zg-status");
  private readonly leftOut = make("p", "zg-card-text");
  private readonly missing = make("div", "folder-missing");
  private readonly missingText = make("span");
  private readonly tidy: HTMLButtonElement;
  private readonly progress = make("div", "book-progress");
  private readonly bar = make("progress");
  private readonly far = make("span");
  private readonly stop: HTMLButtonElement;
  private readonly read: HTMLButtonElement;

  constructor(
    private folder: PhotoFolder,
    actions: CardActions,
  ) {
    const id = `folder-${folder.id}`;
    this.path.id = `${id}-path`;
    this.problem.dataset.state = "error";
    this.away.dataset.state = "partial";
    const action = (name: "tidy" | "stop" | "read" | "move" | "remove", run: () => void, kind: "" | "danger" = "") => {
      const made = button(`${id}-${name}`, t(`folders.${name}`), kind);
      // Which folder: the same buttons stand on every card.
      made.setAttribute("aria-describedby", this.path.id);
      made.addEventListener("click", (e) => {
        // Not the second click of a double click on a button whose place this one took.
        if (e.detail <= 1) run();
      });
      return made;
    };
    this.tidy = action("tidy", () => actions.tidy());
    this.stop = action("stop", () => actions.stop());
    this.read = action("read", () => actions.read(this.folder));
    this.read.title = t("folders.read.hint");
    const move = action("move", () => actions.move(this.folder));
    move.title = t("folders.move.hint");
    const remove = action("remove", () => actions.remove(this.folder), "danger");
    this.missing.append(this.missingText, this.tidy);
    this.bar.setAttribute("aria-label", t("folders.progress"));
    this.progress.append(this.bar, this.far, this.stop);
    const buttons = make("div", "zg-card-actions");
    buttons.append(this.read, move, remove);
    this.el.append(this.path, this.facts, this.away, this.problem, this.leftOut, this.missing, this.progress, buttons);
  }

  /** `several`: more than one folder is being read. */
  show(folder: PhotoFolder, problem: string | null, several: boolean, now: number): void {
    this.folder = folder;
    const { reading } = folder;
    const focused = document.activeElement;
    say(this.path, shortPath(folder.path, PATH_CHARS));
    this.path.title = folder.path;
    say(this.facts, factsLine(folder, now));
    this.away.hidden = !folder.away || reading !== null;
    say(this.problem, problem === null ? "" : problemLine(problem));
    say(this.leftOut, leftOutLine(folder.left_out));
    say(this.missingText, missingLine(folder));
    this.missing.hidden = this.missingText.textContent === "";
    this.progress.hidden = reading === null;
    this.read.hidden = reading !== null;
    this.stop.title = several ? t("folders.stop.all") : "";
    if (reading !== null) {
      if (reading.total > 0) {
        this.bar.max = reading.total;
        this.bar.value = reading.done;
      } else {
        this.bar.removeAttribute("value");
      }
      say(this.far, readingLine(reading));
    }
    // A button that went gives the focus to the one that came for it.
    if (focused === this.read && this.read.hidden) this.stop.focus({ preventScroll: true });
    else if ((focused === this.stop && this.progress.hidden) || (focused === this.tidy && this.missing.hidden)) {
      (this.read.hidden ? this.stop : this.read).focus({ preventScroll: true });
    }
  }
}

/** The message line stands below the cards, and many of them push it out of sight. */
function showMessageLine(): void {
  $("message").scrollIntoView({ block: "nearest" });
}

/** Sets a text only if it is another one; without any the line goes. */
function say(el: HTMLElement, text: string): void {
  if (el.textContent !== text) el.textContent = text;
  el.hidden = text === "";
}
