/**
 * The block "Körperdaten": sex, birth year, height, weight and bike weight,
 * only for the energy of tours. With an account it stands on the page
 * "Konto", without one on a page of its own under "Einstellungen"; the page
 * moves the one block there (`mount`). The core checks every value; the page
 * only reads typed numbers and shows the core's error under its field. The
 * password for the server copy is taken out of its field with every try and
 * is never logged.
 */
import { api, isCommandError, type BodyFields, type BodyState, type Sex } from "./api";
import { accountErrorText } from "./account";
import { bodyErrorCode, kgText, parseKg, syncLine, todayStartMs, type BodyErrorCode } from "./body-logic";
import { bodyWords } from "./format";
import { button, field, make, textInput } from "./gear-form";
import { t } from "./i18n";

const SEXES: Sex[] = ["female", "male", "unspecified"];
/** What a fresh form shows as bike weight (the core's default). */
const DEFAULT_BIKE_KG = 14;

export interface BodyFormHost {
  showError(e: unknown): void;
  /** The body data were read or stored; `null`: there are none to show (nobody signed in, or unreadable). */
  stateChanged(state: BodyState | null): void;
}

/** The fields and the error code that belongs to each. */
type FieldName = "birth" | "height" | "weight" | "bike";
const FIELD_OF: Record<Exclude<BodyErrorCode, "body_extra_load" | "body_damaged">, FieldName> = {
  body_birth_year: "birth",
  body_height: "height",
  body_weight: "weight",
  body_bike: "bike",
};

/** A number field with its unit beside it, as in the gear form. */
function numberInput(id: string, mode: "numeric" | "decimal"): HTMLInputElement {
  const input = textInput(id, "gear-number");
  input.inputMode = mode;
  return input;
}

export class BodyForm {
  /** For the self-test only: when a save is made, i.e. the day a changed weight is valid from. */
  now: () => Date = () => new Date();

  readonly root = make("section", "body-block");
  private readonly form = make("form", "gear-form body-form");
  private readonly sex = make("select");
  private readonly inputs: Record<FieldName, HTMLInputElement> = {
    birth: numberInput("body-birth-year", "numeric"),
    height: numberInput("body-height", "decimal"),
    weight: numberInput("body-weight", "decimal"),
    bike: numberInput("body-bike", "decimal"),
  };
  private readonly save = button("body-save", t("body.save"), "", "submit");
  private readonly error = make("p", "zg-form-error");
  private readonly sync = make("p", "hint body-sync");
  private readonly passwordOpen = button("body-password-open", t("body.password"));
  private readonly passwordBox = make("div", "gear-form body-password");
  private readonly password = make("input");
  private readonly passwordError = make("p", "zg-form-error");
  private marked: HTMLInputElement | null = null;
  private state: BodyState | null = null;
  /** The user typed into the form since it was filled: a read does not overwrite it. */
  private typed = false;
  /** Counts what is typed, so that a save keeps what was typed while it ran. */
  private edits = 0;
  private saving = false;
  /** "Speichern" was asked again while a save ran: it runs once more afterwards with what is typed then. */
  private again = false;
  private giving = false;
  /** Counts account changes: an answer for the last account is not shown. */
  private account = 0;
  /** Counts reads and stores: an older read does not replace a newer answer. */
  private reads = 0;

  constructor(private readonly host: BodyFormHost) {
    const head = make("div", "body-head");
    head.append(make("h3", "", t("body.title")), make("span", "hint", t("body.purpose")));
    this.sex.id = "body-sex";
    this.sex.autocomplete = "off";
    this.sex.replaceChildren(...SEXES.map((sex) => new Option(t(`body.sex.${sex}`), sex)));
    const unit = (key: "body.cm" | "body.kg") => make("span", "gear-unit", t(key));
    this.error.id = "body-error";
    this.error.setAttribute("role", "alert");
    this.error.hidden = true;
    this.form.noValidate = true;
    this.form.append(
      field(t("body.sex"), this.sex),
      field(t("body.birth_year"), this.inputs.birth),
      field(t("body.height"), this.inputs.height, unit("body.cm")),
      field(t("body.weight"), this.inputs.weight, unit("body.kg")),
      field(t("body.bike"), this.inputs.bike, unit("body.kg")),
      this.error,
    );
    const actions = make("div", "gear-actions");
    actions.append(this.save);
    this.form.append(actions);
    this.form.addEventListener("submit", (e) => {
      e.preventDefault();
      void this.store();
    });
    // Also the choice of sex sends `input`.
    this.form.addEventListener("input", () => {
      this.typed = true;
      this.edits++;
    });

    this.sync.id = "body-sync";
    this.sync.setAttribute("role", "status");
    this.passwordOpen.hidden = true;
    this.passwordOpen.addEventListener("click", () => this.showPassword(true));
    this.password.id = "body-password";
    this.password.type = "password";
    this.password.autocomplete = "current-password";
    this.passwordError.id = "body-password-error";
    this.passwordError.setAttribute("role", "alert");
    this.passwordError.hidden = true;
    this.password.setAttribute("aria-describedby", this.passwordError.id);
    this.password.addEventListener("keydown", (e) => {
      if (e.key !== "Enter") return;
      e.preventDefault();
      void this.givePassword();
    });
    const submit = button("body-password-submit", t("body.password.submit"));
    submit.addEventListener("click", () => void this.givePassword());
    const cancel = button("body-password-cancel", t("body.password.cancel"));
    cancel.addEventListener("click", () => this.showPassword(false));
    const passwordActions = make("div", "gear-actions");
    passwordActions.append(submit, cancel);
    this.passwordBox.append(field(t("body.password.label"), this.password), this.passwordError, passwordActions);
    this.passwordBox.hidden = true;

    this.root.id = "body-block";
    this.root.append(head, this.form, this.sync, this.passwordOpen, this.passwordBox);
    this.fill(null);
  }

  /**
   * Puts the block into `container`. `primary`: "Speichern" is the main
   * action there (on its own page, not on "Konto", which has one).
   */
  mount(container: HTMLElement, primary: boolean): void {
    if (this.root.parentElement !== container) container.append(this.root);
    this.save.className = primary ? "primary" : "";
  }

  /** Another account (or none): nothing typed or shown of the last one stays. */
  reset(): void {
    this.account++;
    this.again = false;
    this.reads++;
    this.typed = false;
    this.state = null;
    this.hideError();
    this.showPassword(false);
    this.fill(null);
    this.showSync();
    this.host.stateChanged(null);
  }

  /** Reads the body data again; what the user typed and did not save stays. */
  async refresh(): Promise<void> {
    const read = ++this.reads;
    try {
      const state = await api.bodyState();
      if (read === this.reads) this.apply(state);
    } catch (e) {
      if (read !== this.reads) return;
      // Nobody signed in: the sign-in page covers everything.
      if (isCommandError(e) && e.code === "not_signed_in") {
        this.apply(null);
        return;
      }
      if (bodyErrorCode(e) === "body_damaged") {
        this.apply(null);
        this.showError("body_damaged", null);
        return;
      }
      this.host.showError(e);
    }
  }

  /** The first field gets the focus, e.g. after "Körperdaten fehlen" at a tour. */
  focus(): void {
    this.sex.scrollIntoView({ block: "nearest" });
    this.sex.focus({ preventScroll: true });
  }

  private apply(state: BodyState | null): void {
    this.state = state;
    if (!this.typed) this.fill(state?.fields ?? null);
    this.showSync();
    this.host.stateChanged(state);
  }

  /** The values into the fields; without any a fresh form with the default bike weight. */
  private fill(fields: BodyFields | null): void {
    this.sex.value = fields?.sex ?? "unspecified";
    this.inputs.birth.value = fields?.birth_year == null ? "" : String(fields.birth_year);
    this.inputs.height.value = fields?.height_cm == null ? "" : kgText(fields.height_cm);
    this.inputs.weight.value = fields?.weight_kg == null ? "" : kgText(fields.weight_kg);
    this.inputs.bike.value = kgText(fields?.bike_kg ?? DEFAULT_BIKE_KG);
  }

  private showSync(): void {
    const line = this.state ? syncLine(this.state.sync, bodyWords()) : null;
    this.sync.textContent = line?.text ?? "";
    this.sync.hidden = line === null;
    this.passwordOpen.hidden = !line?.action || !this.passwordBox.hidden;
    if (!line?.action && !this.passwordBox.hidden) this.showPassword(false);
  }

  /** What is typed in a field: a number, `null` for empty, `undefined` if it is none. */
  private read(name: FieldName): number | null | undefined {
    const text = this.inputs[name].value.trim();
    if (text === "") return null;
    if (name === "birth") return /^\d{1,4}$/.test(text) ? Number(text) : undefined;
    return parseKg(text) ?? undefined;
  }

  /** "Speichern" (also Enter in a field): the core checks, its error stands under the field. */
  private async store(): Promise<void> {
    if (this.saving) {
      this.again = true;
      return;
    }
    this.hideError();
    const values = {} as Record<FieldName, number | null>;
    for (const [code, name] of Object.entries(FIELD_OF) as [BodyErrorCode, FieldName][]) {
      const value = this.read(name);
      // An empty bike weight is no value either: it has no "unknown".
      if (value === undefined || (name === "bike" && value === null)) {
        this.showError(code, this.inputs[name]);
        return;
      }
      values[name] = value;
    }
    const fields: BodyFields = {
      sex: this.sex.value as Sex,
      birth_year: values.birth,
      height_cm: values.height,
      weight_kg: values.weight,
      bike_kg: values.bike ?? DEFAULT_BIKE_KG,
    };
    const account = this.account;
    const edits = this.edits;
    this.saving = true;
    this.again = false;
    try {
      const state = await api.bodySave(fields, todayStartMs(this.now()));
      if (account !== this.account) return;
      this.reads++;
      // Typed while the save ran: that stays in the fields (and is saved with the next "Speichern").
      if (this.edits === edits) this.typed = false;
      this.apply(state);
    } catch (e) {
      if (account !== this.account) return;
      const code = bodyErrorCode(e);
      const name = code && code in FIELD_OF ? FIELD_OF[code as keyof typeof FIELD_OF] : null;
      if (code) this.showError(code, name ? this.inputs[name] : null);
      else this.host.showError(e);
    } finally {
      this.saving = false;
    }
    if (this.again && account === this.account) {
      this.again = false;
      await this.store();
    }
  }

  /** The text of `code` under the field it is about (or under the form), which is marked invalid. */
  private showError(code: BodyErrorCode, input: HTMLInputElement | null): void {
    this.hideError();
    this.error.textContent = t(`error.${code}`);
    this.error.hidden = false;
    if (input) {
      input.closest(".gear-field")?.after(this.error);
      input.setAttribute("aria-invalid", "true");
      input.setAttribute("aria-describedby", this.error.id);
      this.marked = input;
      input.focus();
    } else {
      this.form.querySelector(".gear-actions")?.before(this.error);
    }
  }

  private hideError(): void {
    this.error.hidden = true;
    this.error.textContent = "";
    this.marked?.removeAttribute("aria-invalid");
    this.marked?.removeAttribute("aria-describedby");
    this.marked = null;
  }

  private showPassword(open: boolean): void {
    this.passwordBox.hidden = !open;
    this.password.value = "";
    this.passwordError.hidden = true;
    this.passwordError.textContent = "";
    this.password.removeAttribute("aria-invalid");
    this.passwordOpen.hidden = open || !(this.state && syncLine(this.state.sync, bodyWords()).action);
    if (open) this.password.focus();
  }

  /** The password of the account, once: the body data are opened and go to the server from then on. */
  private async givePassword(): Promise<void> {
    const password = this.password.value;
    this.password.value = "";
    if (password === "" || this.giving) return;
    const account = this.account;
    this.giving = true;
    try {
      const state = await api.bodyGivePassword(password);
      if (account !== this.account) return;
      this.reads++;
      this.showPassword(false);
      this.apply(state);
    } catch (e) {
      if (account !== this.account) return;
      const code = bodyErrorCode(e);
      this.passwordError.textContent = code ? t(`error.${code}`) : accountErrorText(e);
      this.passwordError.hidden = false;
      this.password.setAttribute("aria-invalid", "true");
      this.password.focus();
    } finally {
      this.giving = false;
    }
  }
}
