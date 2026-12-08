/**
 * The pages of "Karten" about regions: "Meine Karten" (the list, downloads,
 * the catalog) and "Neue Karte bauen". A click selects a row of the list; its
 * actions stand in the bar at the foot of the sidebar. Rendering only.
 */
import { ask, open } from "@tauri-apps/plugin-dialog";
import {
  api,
  isCommandError,
  type Bbox,
  type BuildStatus,
  type MapTemplate,
  type RegionInfo,
  type RegionProgress,
  type RegionsOverview,
  type StepProgress,
} from "./api";
import { fillList, listRow, setSelected, type BarAction, type BarContent } from "./action-bar";
import { bytes } from "./format";
import { t, type MessageKey } from "./i18n";
import type { MapView } from "./map";
import type { PublishPanel } from "./publish";
import { regionRow, type RegionAction, type RegionMark } from "./ui-logic";

const $ = <T extends HTMLElement>(id: string): T => document.getElementById(id) as T;

/** Ask before building anything expected to be larger than this. */
const CONFIRM_BYTES = 5e9;
/** Wait this long after the last change of the area before estimating it. */
const PLAN_DELAY_MS = 300;
const BUILD_STEPS = ["osm", "basemap", "outdoor", "dem", "slope", "contours", "search", "routing", "manifest"] as const;

export interface RegionsPanelHost {
  /** Called whenever the set of installed regions may have changed. */
  onOverview(overview: RegionsOverview): void;
  showRegion(region: RegionInfo): void;
  /** Shows the online map while an area is chosen; `false` brings back the previous style. */
  useOnlineMap(on: boolean): void;
  showMessage(text: string): void;
  showError(error: unknown): void;
  /** The bar of the selected region; `null` hides it. */
  showBar(content: BarContent | null): void;
  /** Shows a page of "Karten": "Meine Karten" once a build has started. */
  opened(section: "maps-regions"): void;
}

/** The text of each mark of a row. */
const MARKS: Record<RegionMark, MessageKey> = {
  update_available: "maps.mark.update_available",
  hidden: "maps.mark.hidden",
  server_older: "maps.mark.server_older",
  server_newer: "maps.mark.server_newer",
  on_server: "maps.mark.on_server",
  only_here: "maps.mark.only_here",
  not_built: "maps.mark.not_built",
  available: "maps.mark.available",
};

/** The list the bar shows a row of. */
const OWNER = "regions";

function stepName(step: string): string {
  return (BUILD_STEPS as readonly string[]).includes(step)
    ? t(`maps.build.step.${step as (typeof BUILD_STEPS)[number]}`)
    : step;
}

function missingName(code: string): string {
  const key = `maps.build.missing.${code}`;
  return ["platform", "repo", "java_version", "docker_daemon"].includes(code) ? t(key as MessageKey) : code;
}

export class RegionsPanel {
  private overview: RegionsOverview | null = null;
  private readonly progress = new Map<string, RegionProgress>();
  /** `null` until the first check is back; building waits for it. */
  private status: BuildStatus | null = null;
  /** The build in progress; also set before its first event arrives. */
  private building: StepProgress | null = null;
  private selecting = false;
  private area: Bbox | null = null;
  private planTimer: number | undefined;
  private planRequest = 0;
  private estimate: number | null = null;
  /** Output of the last failed build, by region. */
  private readonly failures = new Map<string, string>();
  /** The name the running build was started with. */
  private buildName: string | null = null;
  /** The selected row; its actions stand in the bar. */
  private selected: string | null = null;
  /** A build started on "Neue Karte bauen": its row is selected once it is listed. */
  private selectBuilt = false;
  /** In self-tests: answers the questions instead of a dialog. */
  autoConfirm: ((question: string) => boolean) | null = null;
  /** What the server has of each installed region; set once both panels exist. */
  publish: PublishPanel | null = null;

  constructor(
    private readonly view: MapView,
    private readonly host: RegionsPanelHost,
  ) {
    $("catalog-apply").addEventListener("click", () => void this.applySource());
    $<HTMLInputElement>("catalog-source").addEventListener("change", () => void this.applySource());
    $("catalog-choose").addEventListener("click", () => void this.chooseFolder());
    $("build-pick").addEventListener("click", () => this.toggleSelection());
    $("build-name").addEventListener("input", () => this.renderForm());
    $("build-template").addEventListener("change", () => {
      this.schedulePlan();
      this.renderForm();
    });
    $("build-start").addEventListener("click", () => void this.buildNew());
  }

  /** Reads the overview and the build status from the core and renders them. */
  async refresh(): Promise<RegionsOverview | null> {
    // The build check starts programs (docker, java); the list must not wait for it.
    api
      .regionBuildCheck()
      .then((status) => {
        this.status = status;
        if (status.running) this.building = status.running;
        this.render();
      })
      .catch((e) => this.host.showError(e));
    try {
      const overview = await api.regionsOverview();
      this.overview = overview;
      $<HTMLInputElement>("catalog-source").value = overview.source;
      this.render();
      this.host.onOverview(overview);
    } catch (e) {
      this.host.showError(e);
    }
    return this.overview;
  }

  /** Only the bar and the text of the row follow a download: no new buttons under the pointer. */
  onProgress(progress: RegionProgress): void {
    this.progress.set(progress.region, progress);
    this.setRowProgress(progress.region, progress.done, progress.total, downloadText(progress));
  }

  /** The numbers of an upload changed: its row and, if it is selected, the bar follow. */
  onPublishProgress(id: string): void {
    const note = this.publish?.note(id);
    if (!note) return;
    if (note.percent !== null) this.setRowProgress(id, note.percent, 100, note.text);
    if (this.selected === id) this.updateBar();
  }

  private setRowProgress(id: string, value: number, max: number, text: string): void {
    const item = document.querySelector<HTMLElement>(`#region-list li[data-id="${CSS.escape(id)}"]`);
    const bar = item?.querySelector("progress");
    if (!item || !bar) return;
    bar.max = max;
    bar.value = value;
    const line = item.querySelector(".zg-list-progress span");
    if (line) line.textContent = text;
  }

  onBuildProgress(progress: StepProgress): void {
    this.building = progress;
    // A new region appears in the list once its definition is written.
    if (!this.overview?.regions.some((region) => region.id === progress.region)) void this.refresh();
    else this.render();
  }

  // --- choosing an area -------------------------------------------------------

  /** Leaving "Neue Karte bauen" ends choosing an area to build. */
  setActive(active: boolean): void {
    if (!active && this.selecting) this.stopSelection();
  }

  private toggleSelection(): void {
    if (this.selecting) this.stopSelection();
    else {
      this.selecting = true;
      this.host.useOnlineMap(true);
      this.view.startAreaSelection((area) => {
        this.area = area;
        this.schedulePlan();
        this.renderForm();
      });
      this.renderForm();
    }
  }

  private stopSelection(): void {
    this.selecting = false;
    this.view.stopAreaSelection();
    this.host.useOnlineMap(false);
    this.area = null;
    this.estimate = null;
    this.planRequest++;
    $<HTMLSelectElement>("build-template").value = "outdoor";
    $("build-estimate").textContent = "";
    this.renderForm();
  }

  private schedulePlan(): void {
    window.clearTimeout(this.planTimer);
    const request = ++this.planRequest;
    this.estimate = null;
    $("build-estimate").textContent = this.area ? t("maps.build.planning") : "";
    const area = this.area;
    if (!area) return;
    const template = this.template();
    this.planTimer = window.setTimeout(() => {
      api
        .regionBuildPlan(area, template)
        .then((plan) => {
          if (request !== this.planRequest) return;
          this.estimate = plan.estimated_bytes;
          $("build-estimate").textContent = t("maps.build.estimate", {
            width: Math.round(plan.width_km),
            height: Math.round(plan.height_km),
            size: bytes(plan.estimated_bytes),
            extracts: plan.extracts.length,
          });
          this.renderForm();
        })
        .catch((e) => {
          if (request !== this.planRequest) return;
          $("build-estimate").textContent = isCommandError(e)
            ? `${t(`error.${e.code}` as MessageKey) ?? t("error.unknown")} (${e.message})`
            : String(e);
        });
    }, PLAN_DELAY_MS);
  }

  // --- building ---------------------------------------------------------------

  private async buildNew(): Promise<void> {
    const area = this.area;
    const name = $<HTMLInputElement>("build-name").value.trim();
    const template = this.template();
    if (!area || name === "") return;
    if (this.estimate !== null && this.estimate >= CONFIRM_BYTES) {
      const go = await ask(t("maps.build.confirm", { size: bytes(this.estimate) }), { kind: "warning" });
      if (!go) return;
    }
    this.stopSelection();
    $<HTMLInputElement>("build-name").value = "";
    // The progress shows in the list; its row is selected once it is there.
    this.host.opened("maps-regions");
    this.selectBuilt = true;
    await this.build({ name, bbox: area, id: null, refresh: false, template }, name);
  }

  private async build(request: Parameters<typeof api.regionBuildStart>[0], name: string): Promise<void> {
    this.building = { region: request.id ?? "", step: "", index: 0, total: 0 };
    this.buildName = name;
    if (request.id) this.failures.delete(request.id);
    this.render();
    try {
      await api.regionBuildStart(request);
      const region = this.building?.region;
      this.building = null;
      this.buildName = null;
      this.selectBuilt = false;
      this.host.showMessage(t("maps.build.installed", { name }));
      await this.refresh();
      const installed = this.overview?.regions.find((r) => r.id === region);
      if (installed) this.host.showRegion(installed);
    } catch (e) {
      const region = this.building?.region ?? "";
      this.building = null;
      this.buildName = null;
      this.selectBuilt = false;
      if (isCommandError(e) && e.code === "build_cancelled") this.host.showMessage(t("maps.build.cancelled"));
      else {
        if (isCommandError(e) && e.code === "build_failed" && region) this.failures.set(region, e.message);
        this.host.showError(e);
      }
      await this.refresh();
    }
  }

  // --- catalog and list ---------------------------------------------------------

  private async applySource(): Promise<void> {
    try {
      await api.regionsSetSource($<HTMLInputElement>("catalog-source").value);
      await this.refresh();
    } catch (e) {
      this.host.showError(e);
    }
  }

  private async chooseFolder(): Promise<void> {
    const folder = await open({ directory: true, multiple: false });
    if (typeof folder !== "string") return;
    $<HTMLInputElement>("catalog-source").value = folder;
    await this.applySource();
  }

  private async install(region: RegionInfo): Promise<void> {
    region.state = "downloading";
    this.progress.delete(region.id);
    this.render();
    try {
      await api.regionInstall(region.id);
      this.host.showMessage(t("maps.installed", { name: region.name }));
      await this.refresh();
      this.host.showRegion(region);
    } catch (e) {
      if (isCommandError(e) && e.code === "region_cancelled") this.host.showMessage(t("maps.cancelled"));
      else this.host.showError(e);
      await this.refresh();
    }
  }

  /** Asks first: the button no longer stands beside the name. */
  private async remove(region: RegionInfo): Promise<void> {
    const question = t("maps.delete.confirm", { name: region.name });
    const go = this.autoConfirm ? this.autoConfirm(question) : await ask(question, { kind: "warning" });
    if (!go) return;
    try {
      await api.regionDelete(region.id);
      this.failures.delete(region.id);
      // What was selected is gone from this computer, even if the catalog still offers it.
      if (this.selected === region.id) this.select(null);
      this.host.showMessage(t("maps.deleted", { name: region.name }));
    } catch (e) {
      this.host.showError(e);
    }
    await this.refresh();
  }

  /** Shows or hides an installed region; the map and search follow via `refresh`. */
  private async setEnabled(region: RegionInfo, enabled: boolean): Promise<void> {
    try {
      await api.regionSetEnabled(region.id, enabled);
    } catch (e) {
      this.host.showError(e);
    }
    await this.refresh();
  }

  /** The template chosen for a new region. */
  private template(): Exclude<MapTemplate, "fliegen"> {
    return $<HTMLSelectElement>("build-template").value === "urlaub" ? "urlaub" : "outdoor";
  }

  /** "Bauen nicht möglich, es fehlt …", or `null` if nothing is missing (or not known yet). */
  private missingText(): string | null {
    if (!this.status || this.status.missing.length === 0) return null;
    return t("maps.build.missing", { list: this.status.missing.map(missingName).join(", ") });
  }

  /** Why no build can start now, or `null`. */
  private buildBlocked(): string | null {
    if (this.building !== null) return t("maps.build.busy");
    if (this.status === null) return t("maps.build.checking");
    return this.missingText();
  }

  private canBuild(): boolean {
    return this.buildBlocked() === null;
  }

  private renderForm(): void {
    $("build-pick").textContent = t(this.selecting ? "maps.build.pick_stop" : "maps.build.pick");
    $<HTMLButtonElement>("build-pick").disabled = !this.canBuild() && !this.selecting;
    const name = $<HTMLInputElement>("build-name").value.trim();
    $("build-template-hint").textContent = t(`maps.build.template_hint.${this.template()}`);
    $<HTMLButtonElement>("build-start").disabled =
      !this.canBuild() || this.area === null || name === "" || this.estimate === null;
    $("build-hint").textContent =
      this.missingText() ??
      (!this.selecting
        ? ""
        : this.area === null
          ? t(this.view.isDrawingArea() ? "maps.build.pick_second" : "maps.build.pick_hint")
          : [t("maps.build.adjust_hint"), name === "" ? t("maps.build.name_hint") : ""].join(" ").trim());
  }

  // --- the list ---------------------------------------------------------------

  /** Selects the row of region `id` (`null`: none); the bar follows. */
  select(id: string | null): void {
    this.selected = id;
    // Taken back (also by leaving the page) or another row chosen: a build running on selects nothing later.
    this.selectBuilt = false;
    for (const item of document.querySelectorAll<HTMLElement>("#region-list > li")) {
      setSelected(item, item.dataset.id === id);
    }
    this.updateBar();
  }

  /** "4 Regionen · 5,7 GB": the regions installed here. */
  summary(): string {
    const installed = this.overview?.regions.filter((region) => region.installed_version !== null) ?? [];
    if (installed.length === 0) return t("maps.summary.none");
    const size = bytes(installed.reduce((sum, region) => sum + region.size, 0));
    return installed.length === 1
      ? t("maps.summary.one", { size })
      : t("maps.summary.many", { count: installed.length, size });
  }

  /** The name of the region being built, or `null`. */
  buildingName(): string | null {
    const building = this.building;
    if (!building) return null;
    return this.buildName ?? this.overview?.regions.find((region) => region.id === building.region)?.name ?? null;
  }

  /** Draws the list again, as when what the server has changed. */
  redraw(): void {
    this.render();
  }

  private render(): void {
    this.renderForm();
    const overview = this.overview;
    if (!overview) return;
    $("catalog-hint").textContent =
      overview.source === ""
        ? t("maps.catalog.none")
        : overview.catalog_error
          ? t("maps.catalog.error", { reason: overview.catalog_error })
          : overview.regions.length === 0
            ? t("maps.empty")
            : "";
    // Folded away unless there is something to set up or to fix.
    if (overview.source === "" || overview.catalog_error) $<HTMLDetailsElement>("catalog").open = true;

    const building = this.building?.region;
    if (this.selectBuilt && building && overview.regions.some((region) => region.id === building)) {
      this.selected = building;
      this.selectBuilt = false;
    }
    if (this.selected !== null && !overview.regions.some((region) => region.id === this.selected)) {
      this.selected = null;
    }
    fillList($("region-list"), overview.regions.map((region) => this.row(region)));
    this.updateBar();
  }

  /** What `regionRow` makes of `region` in its current state. */
  private rowView(region: RegionInfo) {
    const installed = region.installed_version !== null;
    const publish = this.publish;
    return regionRow({
      state: region.state,
      // Only an installed region can be hidden.
      enabled: !installed || region.enabled,
      buildable: region.buildable,
      // A region without files has nothing to publish.
      hasFiles: region.size > 0,
      building: this.building?.region === region.id,
      server: installed && publish ? publish.serverState(region.id) : "none",
    });
  }

  /** The error of the last build or upload of `region`, if any. */
  private failure(region: RegionInfo): { error: string | null; log: string | null } {
    const building = this.building?.region === region.id;
    return {
      error: region.installed_version !== null ? (this.publish?.note(region.id).error ?? null) : null,
      log: building ? null : (this.failures.get(region.id) ?? null),
    };
  }

  private row(region: RegionInfo): HTMLLIElement {
    const view = this.rowView(region);
    const failure = this.failure(region);
    const template = t(`maps.template.${region.template}`);
    const failed = failure.error !== null || failure.log !== null;
    return listRow({
      key: region.id,
      title: region.name,
      facts: region.state === "not_built" ? template : `${template} · ${bytes(region.size)}`,
      mark: failed ? t("maps.mark.error") : view.mark ? t(MARKS[view.mark]) : undefined,
      markDanger: failed,
      dimmed: region.installed_version !== null && !region.enabled,
      selected: this.selected === region.id,
      progress: view.inRow ? this.rowProgress(region, view.inRow) : undefined,
      onClick: () => this.select(this.selected === region.id ? null : region.id),
    });
  }

  /** Progress, its text and "Abbrechen" of what runs for `region`. */
  private rowProgress(region: RegionInfo, action: RegionAction): HTMLElement[] {
    const bar = document.createElement("progress");
    const text = document.createElement("span");
    const cancel = document.createElement("button");
    cancel.type = "button";
    cancel.textContent = t("maps.cancel");
    cancel.dataset.action = action;
    const run = this.action(action, region, null).run;
    cancel.addEventListener("click", run);
    if (action === "cancel_build") {
      const build = this.building!;
      bar.max = Math.max(build.total, 1);
      bar.value = Math.max(build.index - 1, 0);
      text.textContent =
        build.index === 0
          ? t("maps.build.preparing")
          : t("maps.build.progress", { index: build.index, total: build.total, step: stepName(build.step) });
      return [bar, text, cancel];
    }
    if (action === "cancel_download") {
      const progress = this.progress.get(region.id);
      bar.max = progress?.total ?? region.size;
      bar.value = progress?.done ?? 0;
      text.textContent = progress ? downloadText(progress) : t("maps.downloading");
      return [bar, text, cancel];
    }
    const note = this.publish!.note(region.id);
    text.textContent = note.text;
    // Checking on the server, or just ended: nothing to cancel.
    if (note.blocked !== null) {
      cancel.disabled = true;
      cancel.title = note.blocked;
    }
    if (note.percent === null) return [text, cancel];
    bar.max = 100;
    bar.value = note.percent;
    return [bar, text, cancel];
  }

  /** Shows the bar of the selected row as it is now, or hides it. */
  private updateBar(): void {
    const region = this.overview?.regions.find((r) => r.id === this.selected);
    if (!region) {
      this.selected = null;
      this.host.showBar(null);
      return;
    }
    const view = this.rowView(region);
    const failure = this.failure(region);
    const note = region.installed_version !== null ? this.publish?.note(region.id) : undefined;
    const action = (id: RegionAction) => this.action(id, region, note?.blocked ?? null);
    this.host.showBar({
      owner: OWNER,
      key: region.id,
      title: region.name,
      note: note?.text || undefined,
      error: failure.error ?? undefined,
      log: failure.log ?? undefined,
      primary: view.primary ? action(view.primary) : undefined,
      actions: view.actions.map(action),
      menu: view.menu.map(action),
    });
  }

  /** One action of the bar for `region`; `serverBlocked` greys out those that need the server. */
  private action(id: RegionAction, region: RegionInfo, serverBlocked: string | null): BarAction {
    const build = (refresh: boolean) => () =>
      void this.build({ name: null, bbox: null, id: region.id, refresh, template: null }, region.name);
    const server = (label: MessageKey) => ({
      id,
      label: t(label),
      run: () => this.publish?.run(id as "publish" | "publish_update" | "unpublish", region),
      disabled: serverBlocked ?? undefined,
    });
    const blocked = this.buildBlocked() ?? undefined;
    switch (id) {
      case "show":
        return { id, label: t("maps.show"), run: () => this.host.showRegion(region) };
      case "download":
        return { id, label: t("maps.download"), run: () => void this.install(region) };
      case "update":
        return { id, label: t("maps.update"), run: () => void this.install(region) };
      case "build":
        return { id, label: t("maps.build.build"), run: build(false), disabled: blocked };
      case "rebuild":
        return { id, label: t("maps.build.again"), run: build(true), disabled: blocked };
      case "publish":
        return server("publish.publish");
      case "publish_update":
        return server("publish.update");
      case "unpublish":
        return server("publish.remove");
      case "hide":
        return { id, label: t("maps.hide"), run: () => void this.setEnabled(region, false) };
      case "unhide":
        return { id, label: t("maps.unhide"), run: () => void this.setEnabled(region, true) };
      case "delete":
        return { id, label: t("maps.delete"), run: () => void this.remove(region), danger: true };
      case "cancel_build":
        return { id, label: t("maps.cancel"), run: () => void api.regionBuildCancel() };
      case "cancel_download":
        return { id, label: t("maps.cancel"), run: () => void api.regionCancel(region.id) };
      case "cancel_publish":
        return { id, label: t("maps.cancel"), run: () => this.publish?.run("cancel_publish", region) };
    }
  }
}

function downloadText(progress: RegionProgress): string {
  return t("maps.progress", { done: bytes(progress.done), total: bytes(progress.total) });
}
