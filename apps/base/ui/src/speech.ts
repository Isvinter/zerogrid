/**
 * "Spracherkennung" in the settings: whether whisper-cli and its model are
 * there, the download of the model and the language.
 */
import { api, events, type SpeechLanguage, type WhisperStatus } from "./api";
import { bytes } from "./format";
import { t } from "./i18n";

export interface SpeechHost {
  showMessage(text: string): void;
  showError(e: unknown): void;
  /** The state in a few words, for the row "Spracherkennung". */
  stateChanged(text: string): void;
}

const $ = <T extends HTMLElement>(id: string): T => document.getElementById(id) as T;

export class SpeechSettings {
  private current: WhisperStatus | null = null;
  /** Fraction 0 to 1 of the running download. */
  private progress: number | null = null;
  /** Whether a download started by this page has not returned yet. */
  private loading = false;
  /** Drops answers that arrive after a newer request. */
  private request = 0;
  private readonly listeners: (() => void)[] = [];

  constructor(private readonly host: SpeechHost) {
    $("whisper-download").addEventListener("click", this.action(() => this.download()));
    $("whisper-cancel").addEventListener("click", this.action(() => api.whisperCancel()));
    const language = $<HTMLSelectElement>("whisper-language");
    for (const value of ["de", "auto"] as const) {
      language.add(new Option(t(`speech.language.${value}`), value));
    }
    language.addEventListener(
      "change",
      this.action(async () => {
        try {
          await api.whisperSetLanguage(language.value as SpeechLanguage);
        } finally {
          await this.refresh();
        }
      }),
    );
  }

  async start(): Promise<void> {
    await events.onWhisperProgress((fraction) => {
      if (this.progress === null) return;
      this.progress = fraction;
      this.render();
    });
    await this.refresh();
  }

  /** What is installed, as far as known. */
  status(): WhisperStatus | null {
    return this.current;
  }

  /** Calls `handler` whenever the status was looked up again. */
  onChange(handler: () => void): void {
    this.listeners.push(handler);
  }

  /** Looks again; the program may have been installed meanwhile. */
  async refresh(): Promise<void> {
    const request = ++this.request;
    const status = await api.whisperStatus();
    if (request !== this.request) return;
    this.current = status;
    this.progress = status.downloading ?? (this.loading ? this.progress : null);
    $<HTMLSelectElement>("whisper-language").value = status.language;
    this.render();
    for (const listener of this.listeners) listener();
  }

  private async download(): Promise<void> {
    if (this.progress !== null) return;
    this.loading = true;
    this.progress = 0;
    this.render();
    try {
      const done = await api.whisperDownloadModel();
      this.host.showMessage(t(done ? "speech.downloaded" : "speech.cancelled"));
    } finally {
      this.loading = false;
      this.progress = null;
      await this.refresh();
    }
  }

  private render(): void {
    const status = this.current;
    if (!status) return;
    const program = status.program ? t("speech.program", { path: status.program }) : t("speech.missing");
    const model = status.model ? t("speech.model", { size: bytes(status.model_size_bytes) }) : t("speech.model_missing");
    $("speech-status").textContent = `${program}\n${model}`;
    $("speech-help").hidden = status.program !== null;
    $("whisper-download").hidden = status.model || this.progress !== null;
    $("whisper-cancel").hidden = this.progress === null;
    $("whisper-progress").hidden = this.progress === null;
    const percent = Math.floor((this.progress ?? 0) * 100);
    $("whisper-progress").textContent = this.progress === null ? "" : t("speech.downloading", { percent });
    this.host.stateChanged(
      this.progress !== null
        ? t("settings.speech.loading", { percent })
        : status.program === null
          ? t("settings.speech.no_program")
          : status.model
            ? t("settings.speech.ready")
            : t("settings.speech.no_model"),
    );
  }

  private action(run: () => Promise<void>): () => void {
    return () => {
      this.host.showMessage("");
      run().catch((e) => this.host.showError(e));
    };
  }
}
