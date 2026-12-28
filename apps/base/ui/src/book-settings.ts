/**
 * "Einstellungen → Kreativ": where Ollama listens and which models help with
 * the books. Every change is stored at once and answered with what is there.
 */
import { books, isCommandError, type BookModels } from "./api";
import { addressToStore, DEFAULT_ADDRESS, modelOptions, modelsLine, modelsToStore, type ModelsEdit, type Role } from "./books-logic";
import { FormError } from "./gear-form";
import { t } from "./i18n";

export interface BookSettingsHost {
  showError(e: unknown): void;
  /** Ollama answered, and has a model that writes. */
  modelsThere(): void;
  /** The state in a few words, for the row "Kreativ". */
  stateChanged(text: string): void;
}

const ROLES: Role[] = ["judge", "writer"];

const $ = <T extends HTMLElement>(id: string): T => document.getElementById(id) as T;

export class BookSettings {
  private readonly address = $<HTMLInputElement>("book-models-address");
  private readonly check = $<HTMLButtonElement>("book-models-check");
  private readonly error = new FormError(document.createElement("p"));
  /** What is stored, as far as known; nothing can be changed before. */
  private known: BookModels | null = null;
  /** The address was typed into since it was last stored or shown. */
  private typing = false;
  /** Drops answers that arrive after a newer question. */
  private asked = 0;
  /** One change is stored after the other. */
  private storing: Promise<void> = Promise.resolve();

  constructor(private readonly host: BookSettingsHost) {
    this.address.addEventListener("input", () => (this.typing = true));
    this.address.addEventListener("change", () => this.applyAddress());
    this.address.addEventListener("keydown", (e) => {
      if (e.key === "Enter") this.applyAddress();
    });
    for (const role of ROLES) {
      const select = this.select(role);
      select.addEventListener("change", () => this.store({ [role]: select.value }));
    }
    this.check.addEventListener("click", () => this.applyAddress());
    this.lock(true);
    this.check.disabled = true;
  }

  /** Asks again what Ollama has; it may have been started or changed meanwhile. */
  async refresh(): Promise<void> {
    const asked = ++this.asked;
    $("book-models-status").textContent = t("books.models.checking");
    try {
      await this.storing;
      const models = await books.models();
      if (asked === this.asked) this.render(models);
    } catch (e) {
      if (asked !== this.asked) return;
      $("book-models-status").textContent = "";
      // Reading again harms nothing, also if nothing is known yet.
      this.check.disabled = false;
      this.host.showError(e);
    }
  }

  private select(role: Role): HTMLSelectElement {
    return $<HTMLSelectElement>(`book-models-${role}`);
  }

  private lock(on: boolean): void {
    for (const field of [this.address, ...ROLES.map((role) => this.select(role))]) field.disabled = on;
  }

  /** Stores the address if it is another one, and asks again in any case. */
  private applyAddress(): void {
    if (this.known !== null && addressToStore(this.address.value) !== addressToStore(this.known.address)) {
      this.store({ address: this.address.value });
      return;
    }
    this.typing = false;
    this.error.hide();
    void this.refresh();
  }

  private store(edit: ModelsEdit): void {
    if (edit.address !== undefined) this.typing = false;
    this.storing = this.storing.then(async () => {
      if (this.known === null) return;
      // Only now: the change before may have been refused.
      const { address, judge, writer } = modelsToStore(this.known, edit);
      try {
        await books.setModels(address, judge, writer);
        this.known = { ...this.known, address: address ?? DEFAULT_ADDRESS, chosen: { judge, writer } };
        if (edit.address !== undefined) this.error.hide();
      } catch (e) {
        if (isCommandError(e) && e.code === "not_here") {
          this.error.show("books.models.address.wrong", $("book-models-line"), this.address);
        } else {
          this.host.showError(e);
        }
      }
    });
    void this.refresh();
  }

  private render(models: BookModels): void {
    this.known = models;
    // The one that writes can also label photos.
    if (models.used.writer !== null) this.host.modelsThere();
    this.lock(false);
    this.check.disabled = false;
    // What is being typed, or was refused, stays to be corrected.
    if (!this.typing && this.address.getAttribute("aria-invalid") !== "true" && this.address.value !== models.address) {
      this.address.value = models.address;
    }
    for (const role of ROLES) {
      const select = this.select(role);
      select.replaceChildren(...modelOptions(models, role).map(({ value, label }) => new Option(label, value)));
      select.value = models.chosen[role] ?? "";
    }
    const { ok, text } = modelsLine(models);
    $("book-models-status").textContent = text;
    this.host.stateChanged(
      t(models.problem === null ? "books.models.row.ready" : ok ? "books.models.row.partly" : "books.models.row.plain"),
    );
  }
}
