/** "Einstellungen → Personen": forgets all persons and faces of the open account. */
import { faces, people, type FacesState } from "./api";
import { t } from "./i18n";
import { FacesWatch, rowLine } from "./people-logic";

export interface PeopleSettingsHost {
  confirm(text: string): Promise<boolean>;
  showMessage(text: string): void;
  clearMessage(): void;
  showError(e: unknown): void;
  /** The state in a few words, for the row "Personen". */
  stateChanged(text: string): void;
  /** Nobody is known any more. */
  forgotten(): void;
}

export class PeopleSettings {
  private readonly watch = new FacesWatch(faces.state, () => this.host.stateChanged(rowLine(this.watch.state, this.watch.failed)));
  private acting = false;
  /** Counts the accounts. */
  private account = 0;
  /** For the self-test only: answers the question instead of the dialog. */
  autoConfirm: ((question: string) => boolean) | null = null;

  constructor(private readonly host: PeopleSettingsHost) {
    document.getElementById("people-forget")!.addEventListener("click", () => void this.forget());
  }

  /** The row or the page came into sight. */
  refresh(): void {
    void this.watch.refresh();
  }

  /** `faces:run`. */
  told(state: FacesState): void {
    this.watch.told(state);
  }

  /** Another account is open, or none. */
  reset(): void {
    this.account++;
    this.watch.reset();
  }

  private async forget(): Promise<void> {
    if (this.acting) return;
    this.acting = true;
    this.host.clearMessage();
    const { account } = this;
    const question = `${t("people.forget.question")} ${t("account.photos_stay")}`;
    try {
      const yes = this.autoConfirm ? this.autoConfirm(question) : await this.host.confirm(question);
      if (!yes || account !== this.account) return;
      await people.forgetAll();
      if (account !== this.account) return;
      this.host.forgotten();
      this.host.showMessage(t("people.forgotten"));
    } catch (e) {
      if (account === this.account) this.host.showError(e);
    } finally {
      this.acting = false;
      if (account === this.account) this.refresh();
    }
  }
}
