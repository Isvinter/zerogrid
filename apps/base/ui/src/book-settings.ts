/**
 * "Einstellungen → Kreativ": where Ollama listens and which models help with
 * the books. Every change is stored at once and answered with what is there.
 */
import { books, isCommandError, type BookModels } from "./api";
import { addressToStore, modelOptions, modelsLine, type Role } from "./books-logic";
import { FormError } from "./gear-form";
import { t } from "./i18n";

export interface BookSettingsHost {
  showError(e: unknown): void;
  /** The state in a few words, for the row "Kreativ". */
  stateChanged(text: string): void;
}

const ROLES: Role[] = ["judge", "writer"];

const $ = <T extends HTMLElement>(id: string): T => document.getElementById(id) as T;

export class BookSettings {
  private readonly address = $<HTMLInputElement>("book-models-address");
  private readonly error = new FormError(document.createElement("p"));
  /** Drops answers that arrive after a newer question. */
  private asked = 0;
  /** One change is stored after the other. */
  private storing: Promise<void> = Promise.resolve();

  constructor(private readonly host: BookSettingsHost) {
    this.address.addEventListener("change", () => this.store());
    this.address.addEventListener("keydown", (e) => {
      if (e.key === "Enter") this.store();
    });
    for (const role of ROLES) this.select(role).addEventListener("change", () => this.store());
    $("book-models-check").addEventListener("click", () => this.store());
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
      this.host.showError(e);
    }
  }

  private select(role: Role): HTMLSelectElement {
    return $<HTMLSelectElement>(`book-models-${role}`);
  }

  private store(): void {
    const address = addressToStore(this.address.value);
    const [judge = null, writer = null] = ROLES.map((role) => this.select(role).value || null);
    this.storing = this.storing.then(async () => {
      try {
        await books.setModels(address, judge, writer);
        this.error.hide();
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
    // What is being typed, or was refused, stays to be corrected.
    if (document.activeElement !== this.address && this.address.getAttribute("aria-invalid") !== "true") {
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
