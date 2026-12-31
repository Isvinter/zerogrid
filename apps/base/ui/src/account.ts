/**
 * Accounts in Base: the sign-in page over everything (`AccountGate`) and
 * the section "Konto" (`AccountPanel`). The core decides;
 * the page shows what it says. Passwords and codes are taken out of their
 * fields with every try, live only as long as that try, and are never logged.
 */
import {
  api,
  books,
  calendars,
  isCommandError,
  people,
  photoFolders,
  reviews,
  type AccountDevice,
  type AccountInfo,
  type AccountOverview,
  type Unlocked,
  type Unsynced,
} from "./api";
import { calendarsNote, claimQuestion, forgottenNote, reviewsNote, speakWith } from "./account-logic";
import { currentLocale, t, type MessageKey } from "./i18n";

speakWith(t);

const $ = <T extends HTMLElement>(id: string): T => document.getElementById(id) as T;

/** The fewest characters of a password (`MIN_PASSWORD_CHARS` in `core-sync`), counted after NFC. */
const MIN_PASSWORD_CHARS = 8;

/** Whether the server would refuse this password as too short. */
export function tooShort(password: string): boolean {
  return Array.from(password.normalize("NFC")).length < MIN_PASSWORD_CHARS;
}

/** The German text for an error of an account command. Nothing of it is logged. */
export function accountErrorText(e: unknown): string {
  if (!isCommandError(e)) return t("error.unknown");
  const own = (key: string) => t(`account.error.${key}` as MessageKey);
  switch (e.code) {
    case "wrong_password":
    case "wrong_credentials":
      return own("wrong_password");
    case "too_many_attempts":
      return t("account.error.too_many_attempts", { n: e.retryAfterS ?? 30 });
    case "account_gone":
    case "signed_out":
      return own("account_gone");
    case "account_disabled":
    case "disabled":
      return own("account_disabled");
    case "no_local_password":
    case "expired_code":
    case "invalid_code":
    case "weak_password":
    case "not_a_server":
    case "accounts_off":
    case "unreachable":
    case "no_server_address":
    case "not_signed_in":
      return own(e.code);
    case "busy":
    case "bad_address":
    case "other_account_entry":
      return t(`error.${e.code}`);
    case "server_not_found":
    case "server_unsupported":
    case "server_error":
      return own("server");
    default:
      return `${t("error.unknown")} (${e.code})`;
  }
}

/**
 * "Noch nicht am Server: 2 Touren, 1 Route. Das geht dabei verloren.",
 * counts of 0 left out, and a sentence of its own for the body data; empty
 * if nothing would be lost.
 */
export function unsyncedWarning(unsynced: Unsynced): string {
  const parts = (["tours", "media", "routes", "flights", "gear", "modules", "lists"] as const)
    .filter((kind) => unsynced[kind] > 0)
    .map((kind) => t(`account.remove.${kind}.${unsynced[kind] === 1 ? "one" : "many"}`, { n: unsynced[kind] }));
  const sentences = parts.length === 0 ? [] : [t("account.remove.unsynced", { what: parts.join(", ") })];
  if (unsynced.body) sentences.push(t("account.remove.body"));
  return sentences.join(" ");
}

// --- questions ---------------------------------------------------------------

/** The answer the open question waits for, if one is open. */
let answer: ((yes: boolean) => void) | null = null;
let questionsWired = false;

function answerQuestion(yes: boolean): void {
  const resolve = answer;
  answer = null;
  const dialog = $<HTMLDialogElement>("account-confirm");
  if (dialog.open) dialog.close();
  resolve?.(yes);
}

/**
 * Asks in a dialog of the page, with its own label for "yes" and
 * "Abbrechen" for no; Escape is no. A question still open is answered no.
 */
export function askAccount(question: string, yes: string): Promise<boolean> {
  const dialog = $<HTMLDialogElement>("account-confirm");
  if (!questionsWired) {
    questionsWired = true;
    $("account-confirm-yes").addEventListener("click", () => answerQuestion(true));
    $("account-confirm-no").addEventListener("click", () => answerQuestion(false));
    // Escape. The event comes later than `close()`: by then another question may be open.
    dialog.addEventListener("close", () => {
      if (!dialog.open) answerQuestion(false);
    });
  }
  answerQuestion(false);
  $("account-confirm-text").textContent = question;
  $("account-confirm-yes").textContent = yes;
  return new Promise((resolve) => {
    answer = resolve;
    dialog.showModal();
    $("account-confirm-no").focus();
  });
}

/** The question open, if any, is answered no: it was about the account that went. */
export function dropAccountQuestion(): void {
  answerQuestion(false);
}

/** The account opened last on this computer, else the first one; `null` without accounts. */
export function lastSignedIn(accounts: AccountInfo[]): string | null {
  let last: AccountInfo | null = null;
  for (const account of accounts) {
    if ((account.last_login_at ?? -Infinity) > (last?.last_login_at ?? -Infinity)) last = account;
  }
  return (last ?? accounts[0])?.user_id ?? null;
}

// --- the sign-in page ----------------------------------------------------------

export interface AccountGateHost {
  /** The address of "Verbindungen → Server" was stored from this page. */
  serverChanged(): void;
  /** How the account `user` was opened; `null`: at the server, nothing to tell. */
  unlocked(how: Unlocked | null, user: string): void;
}

type GateMode = "unlock" | "other" | "invite";

/** What lies behind the sign-in page and must not be used while it is shown. */
const BEHIND = ["rail", "sidebar", "main-column", "pair-dialog"];

/**
 * The sign-in page. It covers everything while nobody is signed in; while
 * the computer has no account it is opened from "Verbindungen → Server" and can be
 * left again.
 */
export class AccountGate {
  private overview: AccountOverview | null = null;
  private mode: GateMode = "unlock";
  /** Opened from "Verbindungen → Server" while there is no account. */
  private voluntary = false;
  /** The account chosen on the page. */
  private picked: string | null = null;
  private working = false;
  /** The accounts could not be read: the page offers to try again. */
  private retry: (() => Promise<void>) | null = null;

  constructor(private readonly host: AccountGateHost) {
    const enter = (id: string, run: () => void) =>
      $(id).addEventListener("keydown", (e) => {
        if ((e as KeyboardEvent).key !== "Enter") return;
        e.preventDefault();
        run();
      });
    $("account-unlock").addEventListener("click", () => void this.unlock());
    enter("account-password", () => void this.unlock());
    $("account-other-submit").addEventListener("click", () => void this.signIn());
    enter("account-other-password", () => void this.signIn());
    $("account-invite-submit").addEventListener("click", () => void this.redeem());
    enter("account-invite-repeat", () => void this.redeem());
    $("account-other").addEventListener("click", () => this.setMode("other"));
    $("account-invite").addEventListener("click", () => this.setMode("invite"));
    $("account-back").addEventListener("click", () => this.setMode("unlock"));
    $("account-gate-cancel").addEventListener("click", () => this.leave());
    $("account-retry").addEventListener("click", () => void this.tryAgain());
    // Keys go nowhere behind the page (photos, map): before anyone else hears them.
    window.addEventListener(
      "keydown",
      (e) => {
        if (!this.shown()) return;
        const target = e.target instanceof Node ? e.target : null;
        if (target && ($("account-gate").contains(target) || $("account-confirm").contains(target))) return;
        e.stopImmediatePropagation();
        e.preventDefault();
      },
      true,
    );
  }

  async refresh(): Promise<void> {
    this.apply(await api.accountOverview());
  }

  shown(): boolean {
    return !$("account-gate").hidden;
  }

  /** Shows the page whenever nobody is signed in, and only then (or when asked for). */
  apply(overview: AccountOverview): void {
    const wasShown = this.shown();
    this.overview = overview;
    this.retry = null;
    const ids = overview.accounts.map((account) => account.user_id);
    if (this.picked === null || !ids.includes(this.picked) || overview.current) {
      this.picked = lastSignedIn(overview.accounts);
    }
    if (overview.state === "signed_in" || (overview.state === "no_accounts" && !this.voluntary)) {
      this.voluntary = false;
      this.hide();
      return;
    }
    if (overview.state === "signed_out") {
      this.voluntary = false;
      if (!wasShown) {
        this.mode = "unlock";
        this.say("");
      }
    }
    this.show();
  }

  /**
   * The accounts could not be read: whether anyone may see anything is not
   * known, so the page covers everything and offers `retry`.
   */
  unavailable(retry: () => Promise<void>): void {
    this.retry = retry;
    this.voluntary = false;
    this.show();
    this.say(t("account.unavailable"), true);
    $("account-retry").focus();
  }

  /** Says on the page what the message line behind it cannot. */
  tell(text: string): void {
    this.say(text, true);
  }

  private async tryAgain(): Promise<void> {
    const retry = this.retry;
    if (retry === null || this.working) return;
    this.working = true;
    this.say(t("account.working"));
    this.render();
    try {
      await retry();
    } finally {
      this.working = false;
      if (this.shown()) this.render();
    }
  }

  /** "Konto anmelden" or "Einladung einlösen" in "Verbindungen → Server", while there is no account. */
  async open(mode: "other" | "invite"): Promise<void> {
    this.voluntary = true;
    this.mode = mode;
    this.say("");
    try {
      // The address may have been set in "Verbindungen → Server" since.
      await this.refresh();
    } catch (e) {
      if (this.overview) this.apply(this.overview);
      this.say(accountErrorText(e), true);
    }
  }

  private leave(): void {
    if (!this.voluntary) return;
    this.voluntary = false;
    this.hide();
  }

  private setMode(mode: GateMode): void {
    this.mode = mode;
    this.say("");
    this.render();
    this.focusField();
  }

  private show(): void {
    const gate = $("account-gate");
    const opening = gate.hidden;
    gate.hidden = false;
    for (const id of BEHIND) $(id).inert = true;
    this.render();
    if (opening) this.focusField();
  }

  /** Hides the page; nothing typed into it stays. */
  private hide(): void {
    $("account-gate").hidden = true;
    for (const id of BEHIND) $(id).inert = false;
    for (const id of [
      "account-password",
      "account-login",
      "account-other-password",
      "account-invite-code",
      "account-invite-password",
      "account-invite-repeat",
      "account-server",
    ]) {
      $<HTMLInputElement>(id).value = "";
    }
    this.say("");
  }

  private accounts(): AccountInfo[] {
    return this.overview?.accounts ?? [];
  }

  private render(): void {
    const accounts = this.accounts();
    if (this.mode === "unlock" && accounts.length === 0) this.mode = "other";
    const failed = this.retry !== null;
    const mode = this.mode;
    $("account-failed").hidden = !failed;
    $("account-server-field").hidden = failed || (this.overview?.server ?? "") !== "";
    $("account-unlock-part").hidden = failed || mode !== "unlock";
    $("account-other-form").hidden = failed || mode !== "other";
    $("account-invite-form").hidden = failed || mode !== "invite";
    $("account-other").hidden = failed || mode === "other";
    $("account-invite").hidden = failed || mode === "invite";
    $("account-back").hidden = failed || mode === "unlock" || accounts.length === 0;
    $("account-gate-cancel").hidden = failed || !this.voluntary;
    $<HTMLButtonElement>("account-retry").disabled = this.working;
    $("account-picks").replaceChildren(
      ...accounts.map((account) => {
        const button = document.createElement("button");
        button.type = "button";
        button.className = "account-pick";
        button.setAttribute("role", "radio");
        button.setAttribute("aria-checked", String(account.user_id === this.picked));
        button.dataset.user = account.user_id;
        button.textContent = account.display;
        button.addEventListener("click", () => {
          this.picked = account.user_id;
          this.say("");
          this.render();
          $("account-password").focus();
        });
        return button;
      }),
    );
    // The message stands under the fields of what is being done.
    const part = failed
      ? "account-failed"
      : { unlock: "account-unlock-part", other: "account-other-form", invite: "account-invite-form" }[mode];
    $(part).append($("account-message"));
    for (const id of ["account-unlock", "account-other-submit", "account-invite-submit"]) {
      $<HTMLButtonElement>(id).disabled = this.working;
    }
  }

  /** A dialog that was open above the page had the focus, and gave it to what lies behind. */
  takeFocus(): void {
    if (this.shown() && !$("account-gate").contains(document.activeElement)) this.focusField();
  }

  private focusField(): void {
    const first = {
      unlock: "account-password",
      other: "account-login",
      invite: "account-invite-code",
    }[this.mode];
    const server = $<HTMLInputElement>("account-server");
    ($("account-server-field").hidden || server.value !== "" ? $(first) : server).focus();
  }

  private say(text: string, error = false): void {
    const message = $("account-message");
    message.textContent = text;
    message.className = error ? "error" : "";
  }

  /**
   * Stores a typed address first, if the page asks for one. `needed`: the
   * server must be known (to sign in), not only the password here.
   */
  private async prepareServer(needed: boolean): Promise<boolean> {
    if ($("account-server-field").hidden) return true;
    const address = $<HTMLInputElement>("account-server").value.trim();
    if (address === "") {
      if (needed) this.say(t("account.error.no_server_address"), true);
      return !needed;
    }
    await api.accountSetServer(address);
    this.host.serverChanged();
    this.overview = await api.accountOverview();
    this.render();
    return true;
  }

  /** Runs one try; only one at a time, and its error stands under the fields. */
  private async attempt(run: () => Promise<void>, failed?: (code: string) => void): Promise<void> {
    if (this.working) return;
    this.working = true;
    this.say(t("account.working"));
    this.render();
    try {
      await run();
      if (this.shown() && $("account-message").textContent === t("account.working")) this.say("");
    } catch (e) {
      this.say(accountErrorText(e), true);
      if (isCommandError(e)) failed?.(e.code);
    } finally {
      this.working = false;
      if (this.shown()) this.render();
    }
  }

  private async unlock(): Promise<void> {
    const field = $<HTMLInputElement>("account-password");
    const password = field.value;
    const user = this.picked;
    if (this.working || user === null) return;
    field.value = "";
    await this.attempt(
      async () => {
        if (!(await this.prepareServer(false))) return;
        const how = await api.accountUnlock(user, password);
        this.host.unlocked(how === "online" ? null : how, user);
      },
      (code) => {
        // Signed out at the server: only signing in anew helps.
        if (code !== "account_gone") return;
        const text = $("account-message").textContent ?? "";
        this.mode = "other";
        $<HTMLInputElement>("account-login").value = this.accounts().find((a) => a.user_id === user)?.login ?? "";
        this.render();
        this.say(text, true);
        $("account-other-password").focus();
      },
    );
    field.focus();
  }

  /**
   * Signs in by `attempt`; asks first if entries without owner would go to
   * the account, then tries again with `claim`. `name`: the account, if known.
   */
  private async withClaim(attempt: (claim: boolean) => Promise<AccountInfo>, name: string | null): Promise<void> {
    let info: AccountInfo;
    try {
      info = await attempt(false);
    } catch (e) {
      if (!isCommandError(e) || e.code !== "claim_needed" || !e.claim) throw e;
      if (!(await askAccount(claimQuestion(e.claim, name), t("account.claim.yes")))) return;
      info = await attempt(true);
    }
    this.host.unlocked(null, info.user_id);
  }

  private async signIn(): Promise<void> {
    if (this.working) return;
    const login = $<HTMLInputElement>("account-login").value.trim();
    const field = $<HTMLInputElement>("account-other-password");
    const password = field.value;
    field.value = "";
    await this.attempt(async () => {
      if (!(await this.prepareServer(true))) return;
      await this.withClaim((claim) => api.accountSignIn(login, password, claim), login);
    });
    if (this.shown()) field.focus();
  }

  private async redeem(): Promise<void> {
    if (this.working) return;
    // The code stays in its field after a failed or cancelled try, for the
    // next one; it goes when the page is hidden.
    const code = $<HTMLInputElement>("account-invite-code").value.trim();
    const fields = [$<HTMLInputElement>("account-invite-password"), $<HTMLInputElement>("account-invite-repeat")];
    const [password, repeat] = fields.map((field) => field.value);
    for (const field of fields) field.value = "";
    if (password !== repeat) {
      this.say(t("account.error.mismatch"), true);
      fields[0].focus();
      return;
    }
    if (tooShort(password)) {
      this.say(t("account.error.weak_password"), true);
      fields[0].focus();
      return;
    }
    await this.attempt(async () => {
      if (!(await this.prepareServer(true))) return;
      await this.withClaim((claim) => api.accountRedeemInvite(code, password, claim), null);
    });
    if (this.shown()) fields[0].focus();
  }
}

// --- the section "Konto" ----------------------------------------------------------

export interface AccountPanelHost {
  /** "Abmelden": saves what the page still holds and locks. */
  lock(): Promise<void>;
  /** Saves what the page still holds, before the account is removed; never fails. */
  save(): Promise<void>;
  /** The account is gone, and with it its section, but this went wrong. */
  removedWith(e: unknown): void;
}

/** "gerade eben", "vor 5 Minuten", "gestern" … */
export function relativeTime(ms: number, now = Date.now()): string {
  const minutes = Math.floor(Math.max(0, now - ms) / 60_000);
  if (minutes < 1) return t("account.when.now");
  if (minutes < 60) return minutes === 1 ? t("account.when.minute") : t("account.when.minutes", { n: minutes });
  const midnight = (time: number) => new Date(time).setHours(0, 0, 0, 0);
  const days = Math.round((midnight(now) - midnight(ms)) / 86_400_000);
  const hours = Math.floor(minutes / 60);
  if (days === 0) return hours === 1 ? t("account.when.hour") : t("account.when.hours", { n: hours });
  if (days === 1) return t("account.when.yesterday");
  return t("account.when.days", { n: days });
}

function date(ms: number): string {
  return new Date(ms).toLocaleDateString(currentLocale(), { day: "2-digit", month: "2-digit", year: "numeric" });
}

/** An address as people write it: without the slash at the end. */
const shortAddress = (address: string) => address.replace(/\/$/, "");

/** The section "Konto", with "Abmelden"; the rail shows who is signed in. */
export class AccountPanel {
  private overview: AccountOverview | null = null;
  /** How the open account was unlocked, if that is worth telling. */
  private notice: { how: Unlocked; user: string } | null = null;
  private devicesRead = 0;
  private codeRequest = 0;
  private codeTimer: number | undefined;
  /** The account is being removed: one try at a time. */
  private removing = false;
  /** Counts the openings of the dialog: a late answer for an earlier one is not shown. */
  private removeOpened = 0;

  constructor(private readonly host: AccountPanelHost) {
    $("account-lock").addEventListener("click", () => void this.host.lock());
    $("account-add-device").addEventListener("click", () => void this.addDevice());
    $("account-device-code-close").addEventListener("click", () => this.closeCode());
    $("account-change-password").addEventListener("click", () => this.showPasswordForm(true));
    $("account-password-cancel").addEventListener("click", () => this.showPasswordForm(false));
    $("account-password-save").addEventListener("click", () => void this.changePassword());
    $("account-password-repeat").addEventListener("keydown", (e) => {
      if (e.key !== "Enter") return;
      e.preventDefault();
      void this.changePassword();
    });
    $("account-remove").addEventListener("click", () => void this.openRemove());
    $("account-remove-cancel").addEventListener("click", () => this.closeRemove());
    $("account-remove-confirm").addEventListener("click", () => void this.removeAccount());
    const password = $<HTMLInputElement>("account-remove-password");
    password.addEventListener("input", () => this.renderRemove());
    password.addEventListener("keydown", (e) => {
      if (e.key !== "Enter") return;
      e.preventDefault();
      void this.removeAccount();
    });
    // Escape: nothing typed stays.
    $("account-remove-dialog").addEventListener("close", () => this.closeRemove());
  }

  /** Reads the account and its devices again. */
  async refresh(): Promise<void> {
    this.apply(await api.accountOverview());
    await this.refreshDevices();
  }

  /** Whose account the section shows; nothing of another one stays. */
  apply(overview: AccountOverview): void {
    const before = this.overview?.current?.user_id ?? null;
    const now = overview.current?.user_id ?? null;
    this.overview = overview;
    if (this.notice && this.notice.user !== now) this.notice = null;
    if (before !== now) {
      dropAccountQuestion();
      this.closeCode();
      this.showPasswordForm(false);
      this.closeRemove();
      this.devicesRead++;
      $("account-devices").replaceChildren();
      $("account-devices-error").hidden = true;
      this.say("");
    }
    this.render();
    if (before !== now && overview.current && !$("view-account").hidden) void this.refreshDevices();
  }

  /** Told by the sign-in page; `null`: nothing to tell. */
  setUnlocked(how: Unlocked | null, user: string): void {
    this.notice = how === null ? null : { how, user };
    this.render();
  }

  private render(): void {
    const current = this.overview?.current ?? null;
    $("account-line").textContent = current
      ? t("account.line", { display: current.display, login: current.login, server: shortAddress(current.server) })
      : "";
    const notice = current && this.notice?.user === current.user_id ? this.notice.how : null;
    $("account-notice").hidden = notice === null;
    $("account-notice").textContent =
      notice === "offline"
        ? t("account.offline")
        : notice === "other_server"
          ? t("account.other_server", { server: shortAddress(current?.server ?? "") })
          : "";
  }

  private say(text: string, error = false): void {
    const message = $("account-panel-message");
    message.textContent = text;
    message.className = error ? "hint error" : "hint";
  }

  private async refreshDevices(): Promise<void> {
    const read = ++this.devicesRead;
    const error = $("account-devices-error");
    if (!this.overview?.current) return;
    try {
      const devices = await api.accountDevices();
      if (read !== this.devicesRead) return;
      error.hidden = true;
      $("account-devices").replaceChildren(...devices.map((device) => this.row(device)));
    } catch (e) {
      if (read !== this.devicesRead) return;
      $("account-devices").replaceChildren();
      error.textContent = accountErrorText(e);
      error.hidden = false;
    }
  }

  private row(device: AccountDevice): HTMLElement {
    const item = document.createElement("li");
    item.dataset.id = device.id;
    const text = document.createElement("div");
    text.className = "text";
    const name = document.createElement("span");
    name.className = "name";
    name.textContent = device.name;
    const meta = document.createElement("span");
    meta.className = "meta";
    meta.textContent = [
      t(`account.app.${device.app}`),
      t("account.device.since", { date: date(device.created_at_ms) }),
      t("account.device.seen", { when: relativeTime(device.last_seen_ms) }),
    ].join(" · ");
    text.append(name, meta);
    item.append(text);
    if (device.current) {
      const here = document.createElement("span");
      here.className = "this";
      here.textContent = t("account.device.this");
      item.append(here);
    } else {
      const remove = document.createElement("button");
      remove.type = "button";
      remove.textContent = t("account.device.remove");
      remove.addEventListener("click", () => void this.remove(device));
      item.append(remove);
    }
    return item;
  }

  private async remove(device: AccountDevice): Promise<void> {
    const question = t("account.device.remove_confirm", { name: device.name });
    if (!(await askAccount(question, t("account.device.remove")))) return;
    try {
      await api.accountRemoveDevice(device.id);
      this.say("");
    } catch (e) {
      this.say(accountErrorText(e), true);
    }
    await this.refreshDevices();
  }

  /** "Gerät hinzufügen": QR code and code until it runs out. */
  private async addDevice(): Promise<void> {
    const request = ++this.codeRequest;
    try {
      const code = await api.accountDeviceCode();
      if (request !== this.codeRequest) return;
      // The image comes from the core (`qr_svg`), not from outside.
      $("account-device-qr").innerHTML = code.svg;
      $("account-device-code-text").textContent = code.code;
      $("account-device-code").hidden = false;
      window.clearTimeout(this.codeTimer);
      this.codeTimer = window.setTimeout(() => this.closeCode(), code.expiresInS * 1000);
      this.say("");
    } catch (e) {
      if (request === this.codeRequest) this.say(accountErrorText(e), true);
    }
  }

  /** Takes the code off the page; a late answer for it is not shown. */
  private closeCode(): void {
    this.codeRequest++;
    window.clearTimeout(this.codeTimer);
    $("account-device-code").hidden = true;
    $("account-device-qr").replaceChildren();
    $("account-device-code-text").textContent = "";
  }

  private showPasswordForm(open: boolean): void {
    $("account-password-form").hidden = !open;
    $("account-change-password").hidden = open;
    for (const id of ["account-password-old", "account-password-new", "account-password-repeat"]) {
      $<HTMLInputElement>(id).value = "";
    }
    if (open) {
      this.say("");
      $("account-password-old").focus();
    }
  }

  /** "Dieses Konto von diesem Rechner entfernen": the dialog, with what would be lost. */
  private async openRemove(): Promise<void> {
    const current = this.overview?.current;
    if (!current) return;
    const opened = ++this.removeOpened;
    const dialog = $<HTMLDialogElement>("account-remove-dialog");
    $("account-remove-text").textContent = t("account.remove.text", { name: current.display });
    $<HTMLInputElement>("account-remove-password").value = "";
    this.sayRemove("");
    let warning = "";
    try {
      warning = unsyncedWarning(await api.accountUnsynced());
    } catch (e) {
      api.log("error", `unsynced: ${isCommandError(e) ? e.code : String(e)}`);
    }
    let count = 0;
    try {
      count = await books.ofAccount();
    } catch (e) {
      api.log("error", `books: ${isCommandError(e) ? e.code : String(e)}`);
    }
    let folders = 0;
    try {
      folders = await photoFolders.count();
    } catch (e) {
      api.log("error", `photo folders: ${isCommandError(e) ? e.code : String(e)}`);
    }
    let persons = 0;
    try {
      persons = await people.count();
    } catch (e) {
      api.log("error", `persons: ${isCommandError(e) ? e.code : String(e)}`);
    }
    let ofCalendars = { calendars: 0, own_days: 0, days_unread: false };
    try {
      ofCalendars = await calendars.ofAccount();
    } catch (e) {
      api.log("error", `calendars: ${isCommandError(e) ? e.code : String(e)}`);
    }
    let ofReviews = 0;
    try {
      ofReviews = await reviews.ofAccount();
    } catch (e) {
      api.log("error", `reviews: ${isCommandError(e) ? e.code : String(e)}`);
    }
    // Closed, or opened again, meanwhile; or the account went.
    if (opened !== this.removeOpened || this.overview?.current?.user_id !== current.user_id) return;
    $("account-remove-unsynced").textContent = warning;
    $("account-remove-unsynced").hidden = warning === "";
    $("account-remove-books").textContent = t(count === 1 ? "account.remove.books.one" : "account.remove.books.many", {
      n: count,
    });
    $("account-remove-books").hidden = count === 0;
    const note = calendarsNote(ofCalendars);
    $("account-remove-calendars").textContent = note;
    $("account-remove-calendars").hidden = note === "";
    $("account-remove-reviews").textContent = reviewsNote(ofReviews);
    $("account-remove-reviews").hidden = ofReviews === 0;
    $("account-remove-folders").textContent = forgottenNote(folders, persons);
    $("account-remove-folders").hidden = folders + persons === 0;
    this.renderRemove();
    if (!dialog.open) dialog.showModal();
    $("account-remove-password").focus();
  }

  /** Closes the dialog; nothing typed stays. */
  private closeRemove(): void {
    this.removeOpened++;
    const dialog = $<HTMLDialogElement>("account-remove-dialog");
    $<HTMLInputElement>("account-remove-password").value = "";
    if (dialog.open) dialog.close();
    this.sayRemove("");
  }

  /** "Entfernen" only with a password, and not while a try runs. */
  private renderRemove(): void {
    const empty = $<HTMLInputElement>("account-remove-password").value === "";
    $<HTMLButtonElement>("account-remove-confirm").disabled = empty || this.removing;
  }

  private sayRemove(text: string, error = false): void {
    const message = $("account-remove-message");
    message.textContent = text;
    message.className = error ? "error" : "";
  }

  /** Checks the password and removes the account; `account-changed` shows the rest. */
  private async removeAccount(): Promise<void> {
    const field = $<HTMLInputElement>("account-remove-password");
    const password = field.value;
    if (password === "" || this.removing || !$<HTMLDialogElement>("account-remove-dialog").open) return;
    field.value = "";
    this.removing = true;
    this.renderRemove();
    this.sayRemove(t("account.working"));
    const opened = this.removeOpened;
    try {
      await this.host.save();
      await api.accountRemove(password);
      if (opened === this.removeOpened) this.closeRemove();
    } catch (e) {
      // The account is gone and the dialog with it.
      if (isCommandError(e) && ["books_left", "calendars_left", "reviews_left", "library_left"].includes(e.code)) this.host.removedWith(e);
      else if (opened === this.removeOpened) {
        this.sayRemove(accountErrorText(e), true);
        field.focus();
      }
    } finally {
      this.removing = false;
      this.renderRemove();
    }
  }

  private async changePassword(): Promise<void> {
    const fields = ["account-password-old", "account-password-new", "account-password-repeat"].map((id) =>
      $<HTMLInputElement>(id),
    );
    const [old, next, repeat] = fields.map((field) => field.value);
    for (const field of fields) field.value = "";
    if (next !== repeat) {
      this.say(t("account.error.mismatch"), true);
      return;
    }
    if (tooShort(next)) {
      this.say(t("account.error.weak_password"), true);
      return;
    }
    try {
      await api.accountChangePassword(old, next);
      this.showPasswordForm(false);
      this.say(t("account.password_changed"));
    } catch (e) {
      this.say(accountErrorText(e), true);
    }
  }
}
