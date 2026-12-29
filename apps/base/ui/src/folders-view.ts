/**
 * "Einstellungen → Fotoordner": the folders whose photos Base knows, one card
 * each. They are read in the background; the cards are updated in place, so
 * that the focus and what is marked stay.
 */
import { photoFolders, type FolderTold, type PhotoFolder } from "./api";
import {
  askTidy, factsLine, FolderList, folderPath, isWaiting, leftOutLine, missingLine, moreLine, nothingToTidy, othersRead, problemLine, readingLine,
  removeQuestion, rowLine, rowProblem, speakWith, spoken, tidied, tidyQuestion, UnreadableFiles, type FoldersSeen,
} from "./folders-logic";
import { button, make } from "./gear-form";
import { currentLocale, t } from "./i18n";

speakWith(t, currentLocale);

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
  /** For the self-test only: answers questions instead of the dialog. */
  autoConfirm: ((question: string) => boolean) | null = null;
  /** For the self-test only: the folder that is chosen, instead of the dialog. */
  autoFolder: (() => string | null) | null = null;
  /** One thing at a time: a second click while a dialog opens does nothing. */
  private acting = false;

  constructor(private readonly host: FoldersHost) {
    this.adder.addEventListener("click", () => void this.add());
  }

  /** The page came into sight, or only its row in "Einstellungen", or neither is there. */
  setActive(active: "page" | "row" | null): void {
    // What went on out of sight is not said.
    if (active !== this.active) this.forgetSeen();
    this.active = active;
    if (active !== null) void this.list.refresh();
  }

  /** `library:reading`. */
  told(told: FolderTold): void {
    // How far it is matters only in sight; that it is over always, for its problem.
    if (this.active !== null || "over" in told) this.list.told(told);
    else this.list.hear(told);
  }

  /** Another account is open, or none: nothing of the last one stays. */
  reset(): void {
    this.forgetSeen();
    this.list.reset();
    if (this.active !== null) void this.list.refresh();
  }

  /** Asks for a folder and adds it. */
  add(): Promise<void> {
    return this.act(async (here) => {
      const path = await this.chooseFolder();
      if (path === null || !here()) return;
      const id = await photoFolders.add(path);
      await this.list.refresh();
      if (this.active === "page") this.known.get(id)?.el.scrollIntoView({ block: "nearest" });
    });
  }

  private async chooseFolder(): Promise<string | null> {
    return this.autoFolder ? this.autoFolder() : this.host.chooseFolder();
  }

  private async confirm(question: string): Promise<boolean> {
    return this.autoConfirm ? this.autoConfirm(question) : this.host.confirm(question);
  }

  private forgetSeen(): void {
    this.seen = null;
    this.live.textContent = "";
  }

  /** `here`: the account is still the one it began with. What fails after that is nobody's any more. */
  private act(run: (here: () => boolean) => Promise<void>): Promise<void> {
    if (this.acting) return Promise.resolve();
    this.acting = true;
    this.host.clearMessage();
    const here = this.here();
    return run(here)
      .catch((e: unknown) => {
        if (here()) this.fail(e);
      })
      .finally(() => (this.acting = false));
  }

  private here(): () => boolean {
    const { account } = this.list;
    return () => account === this.list.account;
  }

  private fail(e: unknown): void {
    this.host.showError(e);
    this.showMessageLine();
    // The folder may be gone, or be read by now.
    void this.list.refresh();
  }

  private tell(text: string): void {
    this.host.showMessage(text);
    this.showMessageLine();
  }

  /** The message line stands below the cards, and many of them push it out of sight. */
  private showMessageLine(): void {
    if (this.active === "page") $("message").scrollIntoView({ block: "nearest" });
  }

  private readonly actions: CardActions = {
    read: ({ id }) =>
      void this.act(async () => {
        await photoFolders.read(id);
        await this.list.refresh();
      }),
    stop: () => {
      const here = this.here();
      photoFolders.stop().catch((e: unknown) => {
        if (here()) this.fail(e);
      });
    },
    move: ({ id }) =>
      void this.act(async (here) => {
        const path = await this.chooseFolder();
        if (path === null || !here()) return;
        await photoFolders.move(id, path);
        await this.list.refresh();
      }),
    remove: (folder) =>
      void this.act(async (here) => {
        if (!(await this.confirm(removeQuestion(folder))) || !here()) return;
        await photoFolders.remove(folder.id);
        await this.list.refresh();
      }),
    failed: (e) => this.fail(e),
    tidy: () =>
      void this.act(async (here) => {
        const answer = await askTidy({
          count: photoFolders.tidyCount,
          confirm: (n) => this.confirm(tidyQuestion(this.list.folders ?? [], n)),
          here,
        });
        if (answer === "no") return;
        const gone = answer === "yes" ? await photoFolders.tidy() : 0;
        await this.list.refresh();
        if (here()) this.tell(gone === 0 ? nothingToTidy(this.list.folders ?? []) : tidied(gone));
      }),
  };

  private draw(): void {
    const { folders, failed, problems, over } = this.list;
    const focused = document.activeElement;
    // Without an account the sign-in page covers this one.
    this.failed.hidden = failed === null || failed === "not_signed_in";
    this.failed.textContent = failed === null ? "" : problemLine(failed, "folders.problem.list");
    this.adder.hidden = failed !== null;
    $("folders-none").hidden = failed !== null || folders?.length !== 0;
    $("folders-about-move").hidden = !folders?.length;
    this.host.stateChanged(failed !== null ? rowProblem(failed) : folders === null ? "" : rowLine(folders));
    if (focused === this.adder && failed !== null) this.focusTop();
    this.drawCards(folders ?? [], problems, over);
    if (this.active !== "page" || folders === null || failed !== null) return;
    // Progress changes the folders in place.
    const now = { folders: structuredClone(folders), problems, over };
    const said = spoken(this.seen, now);
    this.seen = now;
    // The same words again are said only if something is new.
    if (said) this.live.textContent = said === this.live.textContent ? `${said}\u00a0` : said;
  }

  /** Something that is always there. */
  private focusTop(): void {
    const top = this.adder.hidden ? document.querySelector<HTMLElement>("#view-folders [data-back]") : this.adder;
    top?.focus({ preventScroll: true });
  }

  private drawCards(folders: PhotoFolder[], problems: Record<string, string>, over: string[]): void {
    const focused = this.cards.contains(document.activeElement);
    for (const [id, card] of this.known) {
      if (folders.some((folder) => folder.id === id)) continue;
      card.leave();
      this.known.delete(id);
    }
    const busy = folders.filter(({ reading }) => reading !== null).length;
    const now = Date.now();
    for (const folder of folders) {
      let card = this.known.get(folder.id);
      if (card === undefined) {
        card = new FolderCard(folder, this.actions);
        this.known.set(folder.id, card);
        // New ones are the last.
        this.cards.append(card.el);
      }
      card.show(folder, problems[folder.id] ?? null, { busy, others: othersRead(folder, folders), waits: isWaiting(folder, folders, this.list.now) }, now);
      if (over.includes(folder.id)) card.unreadable.again();
    }
    this.cards.hidden = folders.length === 0;
    // Its card went.
    if (focused && !this.cards.contains(document.activeElement)) this.focusTop();
  }
}

interface CardActions {
  read(folder: PhotoFolder): void;
  stop(): void;
  move(folder: PhotoFolder): void;
  remove(folder: PhotoFolder): void;
  tidy(): void;
  failed(e: unknown): void;
}

interface Turn {
  /** How many folders are being read or wait. */
  busy: number;
  /** One of them is another one than this. */
  others: boolean;
  /** This one waits. */
  waits: boolean;
}

class FolderCard {
  readonly el = make("li", "zg-card folder-card");
  private readonly title = make("h2", "zg-card-title");
  /** A path that fits, or one that opens to its full length. */
  private readonly path = make("span");
  private readonly longPath = button("", "", "");
  private pathOpen = false;
  /** Names the folder for the buttons of its card; hidden, as the title says it too. */
  private readonly fullPath = make("span");
  private readonly facts = make("p", "zg-card-text");
  private readonly away = make("p", "zg-status", t("folders.away"));
  private readonly problem = make("p", "zg-status");
  readonly unreadable: UnreadableFiles;
  private readonly leftOut = make("p", "zg-card-text");
  private readonly leftOutText = make("span");
  private readonly openFiles: HTMLButtonElement;
  private readonly files = make("div", "folder-files");
  private readonly fileList = make("ul");
  private readonly more = make("p", "zg-card-text");
  private readonly missing = make("div", "folder-missing");
  private readonly missingText = make("span");
  private readonly later = make("p", "zg-card-text", t("folders.tidy.later"));
  private readonly tidy: HTMLButtonElement;
  private readonly remove: HTMLButtonElement;
  private readonly removeLater = make("p", "zg-card-text", t("folders.remove.later"));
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
    this.fullPath.id = `${id}-path`;
    this.fullPath.hidden = true;
    this.longPath.id = `${id}-long-path`;
    this.longPath.className = "folder-path";
    this.longPath.addEventListener("click", () => {
      this.pathOpen = !this.pathOpen;
      this.drawPath();
    });
    this.title.append(this.path, this.longPath);
    this.problem.dataset.state = "error";
    this.away.dataset.state = "partial";
    const action = (name: "tidy" | "stop" | "read" | "move" | "remove", run: () => void, kind: "" | "danger" = "") => {
      const made = button(`${id}-${name}`, t(`folders.${name}`), kind);
      // Which folder: the same buttons stand on every card.
      made.setAttribute("aria-describedby", this.fullPath.id);
      made.addEventListener("click", (e) => {
        // Not the second click of a double click on a button whose place this one took.
        if (e.detail <= 1) run();
      });
      return made;
    };
    this.later.id = `${id}-later`;
    // Not `disabled`: it keeps the focus, and says why.
    this.tidy = action("tidy", () => {
      if (this.tidy.getAttribute("aria-disabled") !== "true") actions.tidy();
    });
    this.tidy.setAttribute("aria-describedby", `${this.fullPath.id} ${this.later.id}`);
    this.stop = action("stop", () => actions.stop());
    this.read = action("read", () => actions.read(this.folder));
    const move = action("move", () => actions.move(this.folder));
    this.removeLater.id = `${id}-remove-later`;
    this.remove = action("remove", () => {
      if (this.remove.getAttribute("aria-disabled") !== "true") actions.remove(this.folder);
    }, "danger");
    this.remove.setAttribute("aria-describedby", `${this.fullPath.id} ${this.removeLater.id}`);
    this.unreadable = new UnreadableFiles(
      () => photoFolders.unreadable(this.folder.id),
      () => this.drawFiles(),
      (e) => actions.failed(e),
    );
    this.openFiles = button(`${id}-unreadable`, "");
    this.openFiles.className = "link";
    this.openFiles.setAttribute("aria-describedby", this.fullPath.id);
    this.openFiles.addEventListener("click", () => this.unreadable.toggle());
    this.leftOut.append(this.leftOutText, this.openFiles);
    this.files.id = `${id}-files`;
    this.openFiles.setAttribute("aria-controls", this.files.id);
    // To scroll it with the keys.
    this.fileList.tabIndex = 0;
    this.fileList.setAttribute("aria-label", t("folders.unreadable.files"));
    this.files.append(make("p", "zg-card-text", t("folders.unreadable.about")), this.fileList, this.more);
    this.missing.append(this.missingText, this.tidy, this.later);
    this.bar.setAttribute("aria-label", t("folders.progress"));
    this.progress.append(this.bar, this.far, this.stop);
    const buttons = make("div", "zg-card-actions");
    buttons.append(this.read, move, this.remove);
    this.drawFiles();
    this.el.append(this.title, this.fullPath, this.facts, this.away, this.problem, this.leftOut, this.files, this.missing, this.progress, buttons, this.removeLater);
  }

  /** The folder is gone. */
  leave(): void {
    this.unreadable.close();
    this.el.remove();
  }

  private drawFiles(): void {
    const { open, files } = this.unreadable;
    const focused = document.activeElement === this.fileList;
    this.openFiles.setAttribute("aria-expanded", String(open));
    this.files.hidden = files === null;
    if (files === null) {
      this.fileList.replaceChildren();
      return;
    }
    const before = [...this.fileList.children].map((line) => line.textContent);
    // The same ones stay as they are, with what is marked and how far it is scrolled.
    if (before.length !== files.length || before.some((file, i) => file !== files[i])) {
      this.fileList.replaceChildren(
        ...files.map((file) => make("li", "", file)),
      );
    }
    this.fileList.hidden = files.length === 0;
    if (focused && this.fileList.hidden) this.openFiles.focus({ preventScroll: true });
    say(this.more, moreLine(this.folder.left_out.unreadable, files.length));
  }

  private drawPath(): void {
    const { path } = this.folder;
    const short = folderPath(this.folder);
    const fits = short === path;
    this.fullPath.textContent = path;
    say(this.path, fits ? path : "");
    say(this.longPath, fits ? "" : this.pathOpen ? path : short);
    this.longPath.setAttribute("aria-label", path);
    this.longPath.setAttribute("aria-expanded", String(this.pathOpen));
    this.longPath.title = this.pathOpen ? "" : path;
  }

  show(folder: PhotoFolder, problem: string | null, { busy, others, waits }: Turn, now: number): void {
    this.folder = folder;
    const { reading } = folder;
    const focused = document.activeElement;
    this.drawPath();
    say(this.facts, factsLine(folder, now));
    this.away.hidden = !folder.away || reading !== null;
    say(this.problem, problem === null ? "" : problemLine(problem));
    const leftOut = leftOutLine(folder.left_out);
    say(this.leftOutText, leftOut.text);
    say(this.openFiles, leftOut.unreadable);
    this.leftOut.hidden = leftOut.text === "";
    if (leftOut.unreadable !== "") this.drawFiles();
    else if (this.unreadable.open) this.unreadable.close();
    say(this.missingText, missingLine(folder));
    this.missing.hidden = this.missingText.textContent === "";
    this.progress.hidden = reading === null;
    this.read.hidden = reading !== null;
    this.tidy.setAttribute("aria-disabled", String(busy > 0));
    this.later.hidden = busy === 0;
    this.remove.setAttribute("aria-disabled", String(others));
    this.removeLater.hidden = !others;
    say(this.stop, t(busy > 1 ? "folders.stop.all" : "folders.stop"));
    this.bar.hidden = waits;
    if (reading !== null) {
      if (reading.total > 0) {
        this.bar.max = reading.total;
        this.bar.value = reading.done;
      } else {
        this.bar.removeAttribute("value");
      }
      say(this.far, waits ? t("folders.waiting") : readingLine(reading));
    }
    // A button that went gives the focus to the one that came for it.
    if (focused === this.read && this.read.hidden) this.stop.focus({ preventScroll: true });
    else if (
      (focused === this.stop && this.progress.hidden) ||
      (focused === this.tidy && this.missing.hidden) ||
      (focused === this.openFiles && this.openFiles.hidden) ||
      (focused === this.fileList && this.files.hidden)
    ) {
      (this.read.hidden ? this.stop : this.read).focus({ preventScroll: true });
    }
  }
}

/** Sets a text only if it is another one; without any the line goes. */
function say(el: HTMLElement, text: string): void {
  if (el.textContent !== text) el.textContent = text;
  el.hidden = text === "";
}
