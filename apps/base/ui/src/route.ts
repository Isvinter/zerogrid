/**
 * The "Route planen" panel: profile, settings, waypoints, result, saved routes.
 * Input and rendering only; routes and their numbers come from the core.
 *
 * A route is a list of waypoints with one leg between each two of them; every
 * leg has its own profile and settings. The form shows and changes the last
 * leg, and new legs take what the form shows.
 *
 * With an account open, saved routes show their sync state, and a route a
 * round changed or deleted is followed in the planner (see `synced`).
 */
import { save } from "@tauri-apps/plugin-dialog";
import { fillList, listRow, rowToFocus, setSelected, type BarContent } from "./action-bar";
import {
  api,
  isCommandError,
  type Fix,
  type KnownPosition,
  type LatLon,
  type LegSpec,
  type Profile,
  type PlanRequest,
  type ProfileInfo,
  type RouteOptionKey,
  type RouteOptions,
  type RoutePlan,
  type RoutePoint,
  type RouteRecord,
  type SourceStatus,
  type SyncStates,
} from "./api";
import { distance, elevation, hours, originText, renderRows } from "./format";
import { t, type MessageKey } from "./i18n";
import type { MapView } from "./map";
import { DISTANCE_AXIS, renderProfileChart } from "./profile-chart";
import { FAILED_COLOR, PROFILE_COLORS } from "./profile-colors";
import { syncBadge } from "./sync";

const $ = <T extends HTMLElement>(id: string): T => document.getElementById(id) as T;

/** Profiles in the order they are offered. */
const ORDER: Profile[] = ["hike", "mtb", "trekking", "road_bike", "longboard", "car", "manual"];
const BIKES: Profile[] = ["mtb", "trekking", "road_bike", "longboard"];
/** The profile "Route hierher" uses: the last one chosen, never the manual one. */
const LAST_PROFILE_KEY = "outdoor.last-route-profile";
/** How long "Route hierher" waits for a first position. */
const POSITION_WAIT_MS = 30_000;
/** Errors of a leg that a straight line can stand in for, and what they tell the user. */
const STRAIGHT_TEXTS: Record<string, MessageKey> = {
  routing_unavailable: "route.straight.no_data",
  route_not_found: "route.straight.no_route",
};

export interface RoutePanelHost {
  showMessage(text: string): void;
  showError(error: unknown): void;
  /** A route to the search result is on the map. */
  routeHereDone(): void;
  /** The bar of the selected saved route; `null` hides it. */
  showBar(content: BarContent | null): void;
  confirm(text: string): Promise<boolean>;
  /** Opens the packing list of the saved route `route`, named `name`. */
  openPackList(route: string, name: string): void;
  /** "Senden an …" for the saved route `route`. */
  send(route: string): void;
}

/** The owner of the bar while a saved route is selected. */
const OWNER = "routes";

/** Where "Route hierher" stands while it needs something from the user. */
type RouteHereStep = "idle" | "choosing" | "waiting" | "tap";

export class RoutePanel {
  private profiles: ProfileInfo[] = [];
  private waypoints: LatLon[] = [];
  /** Leg i runs from waypoint i to i + 1. */
  private legs: LegSpec[] = [];
  /** Inner waypoints where a stage ends, ascending. */
  private stageEnds: number[] = [];
  /** Settings shown in the form: those of the last leg and of new legs. */
  private options: RouteOptions = {};
  private picking = false;
  private plan: RoutePlan | null = null;
  /** Counts requests so that a slow answer cannot replace a newer one. */
  private request = 0;
  /** The last position, and when it arrived: a replay has old time stamps. */
  private position: { lat: number; lon: number; receivedMs: number } | null = null;
  private source: SourceStatus | null = null;
  private hereStep: RouteHereStep = "idle";
  private hereTarget: LatLon | null = null;
  /** Counts the runs of "Route hierher": an answer of an older one is dropped. */
  private hereRun = 0;
  private hereTimer: number | undefined;
  /** Counts the reads of the saved routes: only the newest one is shown. */
  private listReads = 0;
  /** The saved routes and their sync states as last read. */
  private records: RouteRecord[] = [];
  private states: SyncStates = {};
  /** Whether the open account syncs: only then a route shows its sign and "Löschen" asks. */
  private syncing = false;
  /** Whether "Planen" is open. */
  private active = false;
  /** The selected saved route; its actions stand in the bar. */
  private selected: string | null = null;
  /** For self-tests: answers the question of "Löschen" instead of the dialog. */
  autoConfirm: ((question: string) => boolean) | null = null;
  /**
   * The saved route the planner stands for (loaded or saved here), its name
   * then and `planStarts` then: a plan begun since is a change made here.
   */
  private loaded: { id: string; name: string; at: number } | null = null;
  /** Counts the plans asked of the core (`route_plan`, `route_clear`). */
  private planStarts = 0;
  /** Those still on their way. */
  private readonly computing = new Set<Promise<void>>();
  /**
   * Counts what decides anew which route the planner stands for: loading,
   * saving, "Leeren", "Route hierher", another account. A save or a load
   * that awaited meanwhile writes no route and tells nothing once it changed.
   */
  private op = 0;
  /**
   * What asks the core in several steps about the loaded route, one after
   * the other in the order it came: the rounds told of, "Speichern" and
   * loading. Never rejects.
   */
  private syncedChain: Promise<void> = Promise.resolve();
  /** The newest read of the list, and whether it failed. */
  private newestRead: Promise<void> = Promise.resolve();
  private listFailed = false;
  /** Counts account changes: what a round of the last account took is not followed. */
  private accountEpoch = 0;

  constructor(
    private readonly view: MapView,
    private readonly host: RoutePanelHost,
  ) {}

  async start(): Promise<void> {
    this.profiles = await api.routeProfiles();
    const select = $<HTMLSelectElement>("route-profile");
    select.replaceChildren(
      ...ORDER.flatMap((id) => {
        const info = this.profiles.find((p) => p.profile === id);
        if (!info) return [];
        const option = document.createElement("option");
        option.value = id;
        const name = t(`route.profile.${id}`);
        option.textContent = info.available ? name : t("route.profile.not_built", { name });
        option.disabled = !info.available;
        return [option];
      }),
    );
    select.value = this.profiles.find((p) => p.profile === "hike")?.available ? "hike" : "manual";
    select.addEventListener("change", () => {
      this.options = {};
      if (this.profile() !== "manual") localStorage.setItem(LAST_PROFILE_KEY, this.profile());
      this.updateLastLeg();
      this.renderOptions();
      this.renderControls();
    });
    $("route-straight-button").addEventListener("click", () => this.connectStraight());
    $("route-edit").addEventListener("click", () => this.setPicking(!this.picking));
    $("route-undo").addEventListener("click", () => this.removeWaypoint(this.waypoints.length - 1));
    $("route-clear").addEventListener("click", () => {
      this.setPicking(false);
      delete $<HTMLInputElement>("route-name").dataset.auto;
      this.waypoints = [];
      this.legs = [];
      this.stageEnds = [];
      this.loaded = null;
      this.op++;
      this.letGo();
      this.changed();
    });
    $("route-save").addEventListener("click", () => void this.save(false));
    $("route-save-new").addEventListener("click", () => void this.save(true));
    $("route-export").addEventListener("click", () => void this.export());
    this.view.onClick((at) => {
      if (this.hereStep === "tap") this.tappedStart(at);
      else if (this.picking) this.addWaypoint(at);
    });
    this.renderOptions();
    this.renderControls();
    this.renderPlan();
    await this.refreshList();
  }

  // --- "Route hierher" -------------------------------------------------------

  /** A new position; "Route hierher" may be waiting for it. */
  setPosition(fix: Fix): void {
    this.position = { lat: fix.lat, lon: fix.lon, receivedMs: Date.now() };
    if (this.hereStep === "waiting") void this.startFromPosition(this.hereRun);
  }

  /** The position source changed; without one there is nothing to wait for. */
  setSourceStatus(status: SourceStatus | null): void {
    this.source = status;
    if (this.hereStep === "waiting" && !this.sourceRunning()) this.askForStart(false);
  }

  private sourceRunning(): boolean {
    return this.source?.state === "connecting" || this.source?.state === "active";
  }

  private knownPosition(): KnownPosition | null {
    if (!this.position) return null;
    const { lat, lon, receivedMs } = this.position;
    return { lat, lon, age_s: (Date.now() - receivedMs) / 1000 };
  }

  /** Starts a route to `target`, asking first if a route is open. */
  async routeHere(target: LatLon): Promise<void> {
    this.cancelRouteHere();
    this.hereTarget = target;
    const run = this.hereRun;
    if (this.waypoints.length === 0) {
      await this.startFromPosition(run);
      return;
    }
    let unsaved = true;
    try {
      unsaved = await api.routeIsUnsaved(this.shownRequest());
    } catch (e) {
      this.host.showError(e);
    }
    if (run !== this.hereRun) return;
    this.hereStep = "choosing";
    this.renderHere(unsaved ? t("route.here.unsaved") : t("route.here.title"), [
      ["new", "route.here.new", true, () => void this.startFromPosition(run)],
      ["append", "route.here.append", false, () => this.appendTarget()],
      ["cancel", "route.here.cancel", false, () => this.cancelRouteHere()],
    ]);
  }

  /** Ends "Route hierher" where it stands; later answers and positions do nothing. */
  /** Whether a route is being planned that is not saved as it is. */
  async isUnsaved(): Promise<boolean> {
    if (this.waypoints.length === 0) return false;
    return api.routeIsUnsaved(this.shownRequest());
  }

  /**
   * The route on screen as the core plans it: after loading, the request of
   * the saved plan as the core gave it; after a change, what was asked of it.
   */
  shownRequest(): PlanRequest {
    return { waypoints: this.waypoints, legs: this.legs, stage_ends: this.stageEnds };
  }

  /**
   * Another account is open, or none: the core dropped the route being
   * planned, so the page does too, and lists the routes of the account.
   */
  async accountChanged(): Promise<void> {
    this.accountEpoch++;
    this.op++;
    this.loaded = null;
    this.setPicking(false);
    this.cancelRouteHere();
    delete $<HTMLInputElement>("route-name").dataset.auto;
    $<HTMLInputElement>("route-name").value = "";
    this.waypoints = [];
    this.legs = [];
    this.stageEnds = [];
    this.changed();
    await this.refreshList();
  }

  /** Leaving the "plan" section ends waypoint picking and a pending "Route hierher". */
  setActive(active: boolean): void {
    this.active = active;
    this.view.setWaypointsEditable(active);
    if (active) return;
    this.setPicking(false);
    this.cancelRouteHere();
  }

  cancelRouteHere(): void {
    this.hereRun++;
    window.clearTimeout(this.hereTimer);
    if (this.hereStep === "tap") this.view.setPicking(this.picking);
    this.hereStep = "idle";
    this.hereTarget = null;
    $("route-here").hidden = true;
    this.markMainAction();
  }

  private async startFromPosition(run: number): Promise<void> {
    const target = this.hereTarget;
    if (!target) return;
    const position = this.knownPosition();
    let start;
    try {
      start = await api.routeStartCheck(position, target);
    } catch (e) {
      if (run === this.hereRun) this.host.showError(e);
      return;
    }
    // The user chose the start meanwhile: a position no longer decides it.
    if (run !== this.hereRun || this.hereStep === "tap") return;
    if (start === "ready" && position) this.replaceRoute({ lat: position.lat, lon: position.lon }, target);
    else if (start === "other_map") this.askForStart(true);
    else if (this.sourceRunning()) this.waitForPosition(run);
    else this.askForStart(false);
  }

  private waitForPosition(run: number): void {
    if (this.hereStep === "waiting") return;
    this.hereStep = "waiting";
    this.hereTimer = window.setTimeout(() => {
      if (run === this.hereRun) this.askForStart(false);
    }, POSITION_WAIT_MS);
    this.renderHere(t("route.here.waiting"), [
      ["choose-start", "route.here.choose_start", true, () => this.askForStart(false)],
      ["cancel", "route.here.cancel", false, () => this.cancelRouteHere()],
    ]);
  }

  private askForStart(otherMap: boolean): void {
    window.clearTimeout(this.hereTimer);
    this.setPicking(false);
    this.hereStep = "tap";
    this.view.setPicking(true);
    this.renderHere(t(otherMap ? "route.here.other_map" : "route.here.tap"), [
      ["cancel", "route.here.cancel", false, () => this.cancelRouteHere()],
    ]);
  }

  private tappedStart(at: LatLon): void {
    const target = this.hereTarget;
    if (target) this.replaceRoute(at, target);
  }

  private replaceRoute(start: LatLon, target: LatLon): void {
    this.useRouteHereProfile();
    const leg = this.formLeg();
    this.finishRouteHere();
    this.setPicking(false);
    delete $<HTMLInputElement>("route-name").dataset.auto;
    this.waypoints = [start, target];
    this.legs = [leg];
    this.stageEnds = [];
    this.loaded = null;
    this.op++;
    this.letGo();
    this.changed(true);
  }

  /**
   * The core lets the loaded route go, at its turn among the rounds, saves
   * and loads: one of those under way would otherwise make the core stand
   * for a saved route again after it. The plan is not touched (what is on
   * screen is planned by itself), so later plans need not wait for this.
   */
  private letGo(): void {
    this.syncedChain = this.syncedChain.then(() => api.routeDetach()).catch(this.host.showError);
  }

  private appendTarget(): void {
    const target = this.hereTarget;
    if (!target) return;
    this.useRouteHereProfile();
    this.finishRouteHere();
    this.legs = [...this.legs, this.formLeg()];
    this.waypoints = [...this.waypoints, target];
    this.changed(true);
  }

  private finishRouteHere(): void {
    this.cancelRouteHere();
    this.host.routeHereDone();
  }

  /** Shows the last profile in the form. No `change`: the open route stays as it is. */
  private useRouteHereProfile(): void {
    const available = (id: string | null) =>
      id !== null && id !== "manual" && this.profiles.some((p) => p.profile === id && p.available);
    const last = localStorage.getItem(LAST_PROFILE_KEY);
    const profile = available(last) ? last : available("hike") ? "hike" : null;
    if (profile === null || profile === this.profile()) return;
    $<HTMLSelectElement>("route-profile").value = profile;
    this.options = {};
    this.renderOptions();
    this.renderControls();
  }

  private renderHere(text: string, actions: [string, MessageKey, boolean, () => void][]): void {
    $("route-here-text").textContent = text;
    $("route-here-actions").replaceChildren(
      ...actions.map(([action, label, primary, run]) => {
        const button = document.createElement("button");
        button.type = "button";
        button.dataset.action = action;
        button.className = primary ? "primary" : "";
        if (primary) button.dataset.main = "";
        button.textContent = t(label);
        button.addEventListener("click", run);
        return button;
      }),
    );
    $("route-here").hidden = false;
    this.markMainAction();
  }

  /** The first leg that failed in a way a straight line can stand in for. */
  private straightLeg(): number {
    return this.plan?.legs.findIndex((leg) => leg.error !== null && leg.error.code in STRAIGHT_TEXTS) ?? -1;
  }

  private connectStraight(): void {
    const index = this.straightLeg();
    if (index < 0 || index >= this.legs.length) return;
    this.legs = this.legs.map((leg, i) => (i === index ? { profile: "manual", options: {} } : leg));
    this.changed();
  }

  private renderStraight(): void {
    const code = this.plan?.legs[this.straightLeg()]?.error?.code;
    $("route-straight").hidden = code === undefined;
    if (code !== undefined) $("route-straight-text").textContent = t(STRAIGHT_TEXTS[code] as MessageKey);
  }

  private profile(): Profile {
    return $<HTMLSelectElement>("route-profile").value as Profile;
  }

  private setPicking(picking: boolean): void {
    this.picking = picking;
    this.view.setPicking(picking);
    this.renderControls();
  }

  /** What a new leg gets: the profile and settings shown in the form. */
  private formLeg(): LegSpec {
    return { profile: this.profile(), options: { ...this.options } };
  }

  /** The form changed: the last leg follows it. */
  private updateLastLeg(): void {
    if (this.legs.length === 0) return;
    this.legs = [...this.legs.slice(0, -1), this.formLeg()];
    void this.compute(false);
  }

  private addWaypoint(at: LatLon): void {
    if (this.waypoints.length > 0) this.legs = [...this.legs, this.formLeg()];
    this.waypoints = [...this.waypoints, at];
    this.changed();
  }

  private moveWaypoint(index: number, to: LatLon): void {
    this.waypoints = this.waypoints.map((p, i) => (i === index ? to : p));
    this.changed();
  }

  /**
   * Removes a waypoint. Its neighbours are joined by the leg before it (the
   * first point takes its leg along); a stage ending there ends no more.
   */
  private removeWaypoint(index: number): void {
    if (index < 0 || index >= this.waypoints.length) return;
    this.waypoints = this.waypoints.filter((_, i) => i !== index);
    const leg = index === 0 ? 0 : index - 1 === this.legs.length - 1 ? index - 1 : index;
    this.legs = this.legs.filter((_, i) => i !== leg);
    this.stageEnds = this.stageEnds.filter((end) => end !== index).map((end) => (end > index ? end - 1 : end));
    this.changed();
  }

  /** Marks or unmarks an inner waypoint as the end of a stage. */
  private toggleStageEnd(index: number): void {
    if (index <= 0 || index >= this.waypoints.length - 1) return;
    this.stageEnds = this.stageEnds.includes(index)
      ? this.stageEnds.filter((end) => end !== index)
      : [...this.stageEnds, index].sort((a, b) => a - b);
    this.changed();
  }

  private changed(fit = false): void {
    // Only inner waypoints can end a stage.
    this.stageEnds = this.stageEnds.filter((end) => end > 0 && end < this.waypoints.length - 1);
    this.renderWaypoints();
    this.renderControls();
    void this.compute(fit);
  }

  private renderWaypoints(): void {
    this.view.setWaypoints(
      this.waypoints,
      this.stageEnds,
      {
        moved: (index, to) => this.moveWaypoint(index, to),
        removed: (index) => this.removeWaypoint(index),
        stageToggled: (index) => this.toggleStageEnd(index),
      },
      { stageEnd: t("route.waypoint.stage_end"), remove: t("route.waypoint.remove") },
    );
  }

  private renderControls(): void {
    $("route-edit").textContent = t(this.picking ? "route.edit.stop" : "route.edit.start");
    this.markMainAction();
    $<HTMLButtonElement>("route-undo").disabled = this.waypoints.length === 0;
    $<HTMLButtonElement>("route-clear").disabled = this.waypoints.length === 0;
    $("route-hint").textContent = this.picking
      ? t("route.hint.picking")
      : this.profile() === "manual"
        ? t("route.hint.manual")
        : this.waypoints.length === 0
          ? t("route.hint.idle")
          : "";
  }

  /** One slider per setting of the chosen profile, as the core describes them. */
  private renderOptions(): void {
    const specs = this.profiles.find((p) => p.profile === this.profile())?.options ?? [];
    $("route-options").replaceChildren(
      ...specs.map((spec) => {
        const row = document.createElement("label");
        row.className = "field";
        const label = document.createElement("span");
        label.textContent = t(`route.option.${spec.key}`);
        const slider = document.createElement("input");
        slider.type = "range";
        slider.min = String(spec.min);
        slider.max = String(spec.max);
        slider.step = String(spec.step);
        slider.value = String(this.options[spec.key] ?? spec.default);
        slider.dataset.key = spec.key;
        const value = document.createElement("output");
        const show = () => {
          const n = Number(slider.value);
          value.textContent = spec.key === "max_hiking_difficulty" ? `T${n}` : `${Math.round(n * 100)} %`;
        };
        show();
        slider.addEventListener("input", show);
        slider.addEventListener("change", () => {
          this.options = { ...this.options, [spec.key]: Number(slider.value) };
          this.updateLastLeg();
        });
        row.append(label, value, slider);
        return row;
      }),
    );
  }

  /** Asks the core for the route through the waypoints and shows it. */
  private compute(fit: boolean): Promise<void> {
    this.planStarts++;
    const run = this.computeNow(fit);
    this.computing.add(run);
    const done = () => void this.computing.delete(run);
    run.then(done, done);
    return run;
  }

  private async computeNow(fit: boolean): Promise<void> {
    const request = ++this.request;
    if (this.waypoints.length < 2) {
      this.plan = null;
      this.renderPlan();
      await api.routeClear().catch(this.host.showError);
      return;
    }
    this.host.showMessage(t("route.computing"));
    try {
      const plan = await api.routePlan(this.shownRequest());
      if (request !== this.request) return;
      this.plan = plan;
      // Legs a straight line can stand in for have their own message with the button.
      const failed = plan.legs.findIndex((leg) => leg.error !== null && !(leg.error.code in STRAIGHT_TEXTS));
      const error = plan.legs[failed]?.error;
      if (error) {
        this.host.showError({ code: error.code, message: t("route.leg_failed", { n: failed + 1, reason: error.message }) });
      } else this.host.showMessage("");
    } catch (e) {
      if (request !== this.request) return;
      this.plan = null;
      this.host.showError(e);
    }
    this.renderPlan(fit);
  }

  private renderPlan(fit = false): void {
    const plan = this.plan;
    this.view.showRoute(
      (plan?.legs ?? []).map((leg, i) =>
        leg.error
          ? { line: [this.waypoints[i], this.waypoints[i + 1]].filter((p) => p !== undefined), color: FAILED_COLOR, failed: true }
          : { line: leg.line, color: PROFILE_COLORS[leg.profile], failed: false },
      ),
      fit,
    );
    this.view.showProfileCursor(null);
    this.renderStraight();
    $("route-result").hidden = plan === null;
    if (!plan) return;
    const { total } = plan;
    const rows: [MessageKey, string][] = [["stats.distance", distance(total.distance_m)]];
    if (total.ascent_m !== null && total.descent_m !== null) {
      rows.push(["stats.ascent", elevation(total.ascent_m)], ["stats.descent", elevation(total.descent_m)]);
      rows.push(["stats.elevation", `${elevation(total.min_ele_m)} / ${elevation(total.max_ele_m)}`]);
    }
    if (total.time_s !== null) rows.push(["route.time", hours(total.time_s)]);
    renderRows($("route-stats"), rows);
    // Where each stage ends along the profile: the last sample before its end point.
    const stageEnds = plan.request.stage_ends.map((end) =>
      plan.elevation.reduce((at, p) => (p.leg < end ? Math.max(at, p.distance_m) : at), 0),
    );
    renderProfileChart<RoutePoint>($("route-chart"), plan.elevation, (point) => this.view.showProfileCursor(point), DISTANCE_AXIS, {
      colorOf: (point) => PROFILE_COLORS[plan.legs[point.leg]?.profile ?? "manual"],
      stageEnds,
    });
    renderLegend($("route-legend"), plan.legs.map((leg) => leg.profile));
    renderStages($("route-stages"), plan);
    const notes: string[] = [];
    if (total.failed_legs > 0) notes.push(t("route.note.failed_legs", { n: total.failed_legs }));
    if (total.ascent_m === null) notes.push(t("route.note.no_elevation"));
    const scale = plan.legs.find((leg) => BIKES.includes(leg.profile) && leg.max_mtb_scale !== null)?.max_mtb_scale;
    if (scale !== undefined && scale !== null) notes.push(t("route.note.mtb_scale", { scale }));
    $("route-note").textContent = notes.join(" ");
    const name = $<HTMLInputElement>("route-name");
    name.placeholder = t("route.name");
    if (name.dataset.auto !== "no") name.value = this.defaultName(plan);
    name.oninput = () => (name.dataset.auto = "no");
  }

  private defaultName(plan: RoutePlan): string {
    return t("route.default_name", {
      profile: profileNames(plan.legs.map((leg) => leg.profile).join("+")),
      distance: distance(plan.total.distance_m),
    });
  }

  /**
   * Over the route the page stands for, which the core checks as well: if it
   * has another one loaded, it overwrites none and stores a new route.
   */
  private write(asNew: boolean, name: string, request: PlanRequest): Promise<RouteRecord> {
    return asNew ? api.routeSaveNew(name, request) : api.routeSave(name, request, this.loaded?.id ?? null);
  }

  private routeName(): string {
    const name = $<HTMLInputElement>("route-name").value.trim();
    return name === "" && this.plan ? this.defaultName(this.plan) : name;
  }

  /**
   * Overwrites the route loaded or saved last, or stores a new one: what the
   * screen shows, which the core checks. If the core plans another route (a
   * plan asked here was dropped, or a round put a newer plan in its place
   * that is not shown yet), the screen is planned again (a round not shown
   * yet then lets the route go in the core) and saved once more.
   *
   * It takes its turn among the rounds: those told of before the click are
   * handled first, and none is handled while it saves.
   */
  private save(asNew: boolean): Promise<void> {
    const op = ++this.op;
    // The route the user saves, as the click came.
    const clicked = this.loaded;
    this.syncedChain = this.syncedChain.then(() => this.saveNow(asNew, op, clicked));
    return this.syncedChain;
  }

  private async saveNow(asNew: boolean, op: number, clicked: { id: string } | null): Promise<void> {
    try {
      // Decided on what plans on their way leave.
      while (this.computing.size > 0) await Promise.allSettled([...this.computing]);
      // Another route was opened or begun before its turn: said, not silent.
      if (op !== this.op) return this.host.showMessage(t("route.not_saved"));
      const request = this.shownRequest();
      const name = this.routeName();
      let at = this.planStarts;
      let record: RouteRecord;
      try {
        record = await this.write(asNew, name, request);
      } catch (e) {
        if (!isCommandError(e) || e.code !== "route_not_shown" || op !== this.op) throw e;
        await this.compute(false);
        if (op !== this.op) return this.host.showMessage(t("route.not_saved"));
        at = this.planStarts;
        // Once: a second refusal is an error like others.
        record = await this.write(asNew, name, request);
      }
      // Loaded or left meanwhile: that decided; the list shows what was stored.
      if (op !== this.op) return void (await this.refreshList());
      this.loaded = { id: record.id, name: record.name, at };
      await this.refreshList();
      if (op !== this.op) return;
      if (!asNew && clicked !== null && record.id !== clicked.id) {
        // The core had let the route go: stored anew, the other device's plan stays.
        const gone = !this.listFailed && !this.records.some((one) => one.id === clicked.id);
        this.host.showMessage(t(gone ? "route.saved_after_delete" : "route.saved_as_new"));
      } else this.host.showMessage(t("route.saved"));
    } catch (e) {
      if (op === this.op) this.host.showError(e);
    }
  }

  private async export(): Promise<void> {
    try {
      const name = this.routeName();
      const file = name.replace(/[^\p{L}\p{N} ._-]/gu, "_");
      const path = await save({ defaultPath: `${file}.gpx`, filters: [{ name: t("dialog.gpx"), extensions: ["gpx"] }] });
      if (!path) return;
      await api.routeExportGpx(name, path);
      this.host.showMessage(t("tracks.exported", { path }));
    } catch (e) {
      this.host.showError(e);
    }
  }

  /**
   * Shows a saved route with its waypoints and settings, ready to be changed.
   * It takes its turn like a save: a round being handled may let the core's
   * route go, so it ends first, and none is handled while the route loads.
   */
  private load(record: RouteRecord): Promise<void> {
    // The route loaded stays selected, also after a double click toggled it.
    this.select(record.id);
    const op = ++this.op;
    this.syncedChain = this.syncedChain.then(() => this.loadNow(record, op));
    return this.syncedChain;
  }

  private async loadNow(record: RouteRecord, op: number): Promise<void> {
    try {
      // Plans on their way land first: one arriving later would replace the loaded plan in the core.
      while (this.computing.size > 0) await Promise.allSettled([...this.computing]);
      if (op !== this.op) return;
      const at = this.planStarts;
      const plan = await api.routeLoad(record.id);
      // Another route loaded or saved meanwhile: the later click decides.
      // The core must not stand for a route the page does not show.
      if (op !== this.op) return void (await api.routeDetach());
      this.loaded = { id: record.id, name: record.name, at };
      this.setPicking(false);
      this.showSaved(plan, record.name, true);
    } catch (e) {
      this.host.showError(e);
    }
  }

  /** Shows the plan of a saved route with its waypoints and settings; `name` replaces the one shown. */
  private showSaved(plan: RoutePlan, name: string, fit: boolean): void {
    this.request++;
    this.plan = plan;
    this.waypoints = plan.request.waypoints;
    this.legs = plan.request.legs;
    this.stageEnds = plan.request.stage_ends;
    const last = this.legs[this.legs.length - 1];
    this.options = Object.fromEntries(
      Object.entries(last?.options ?? {}).filter(([, value]) => value !== null),
    ) as Partial<Record<RouteOptionKey, number>>;
    if (last) $<HTMLSelectElement>("route-profile").value = last.profile;
    const field = $<HTMLInputElement>("route-name");
    field.value = name;
    field.dataset.auto = "no";
    this.renderOptions();
    this.renderWaypoints();
    this.renderControls();
    this.renderPlan(fit);
  }

  /** Whether the open account syncs its routes: without one, no route has a sign. */
  setSyncing(on: boolean): void {
    if (on === this.syncing) return;
    this.syncing = on;
    this.states = {};
    this.renderList();
    if (on) void this.refreshList();
  }

  /** A round ended: the signs are read again; unchanged, the list stays as it is. */
  refreshStates(): void {
    if (!this.syncing) return;
    const read = this.listReads;
    void this.readStates().then((states) => {
      if (read !== this.listReads) return;
      const keys = Object.keys(states);
      const same = keys.length === Object.keys(this.states).length && keys.every((id) => states[id] === this.states[id]);
      if (same) return;
      this.states = states;
      this.renderList();
    });
  }

  /**
   * A round took these routes from the server: the list is read again (the
   * planner and the name field stay). If the route the planner stands for is
   * among them, the planner follows the core when nothing was changed here
   * since it showed the saved plan: it shows the new plan. Otherwise it lets
   * the route go: the waypoints stay, the core plans what is on screen and no
   * longer stands for the route, so "Speichern" stores a new one. The user is
   * told once, also when the route was deleted elsewhere.
   *
   * Rounds are handled one after the other and never while a save or a load
   * runs; those clicked meanwhile come next and change nothing here. Once the
   * plan is read, the core takes it as shown: from then on the plan is shown
   * or the core lets the route go, unless "Leeren", "Route hierher", a
   * deletion or another account made it do so already. Afterwards the page
   * and the core agree on the loaded route and on the planned one, in
   * whatever order the round and plans asked here came.
   */
  synced(ids: string[]): Promise<void> {
    const epoch = this.accountEpoch;
    this.syncedChain = this.syncedChain.then(() => this.handleSynced(ids, epoch)).catch(this.host.showError);
    return this.syncedChain;
  }

  private async handleSynced(ids: string[], epoch: number): Promise<void> {
    if (epoch !== this.accountEpoch) return;
    await this.refreshList();
    // A read begun meanwhile (a save, a deletion) holds the newer list: it decides.
    for (let newest = this.newestRead; ; newest = this.newestRead) {
      await newest;
      if (newest === this.newestRead) break;
    }
    const loaded = this.loaded;
    if (epoch !== this.accountEpoch || loaded === null || !ids.includes(loaded.id)) return;
    // `undefined`: the list could not be read, whether the route is still there is not known.
    const record = this.listFailed ? undefined : (this.records.find((one) => one.id === loaded.id) ?? null);
    // Plans asked here land first, so that the core tells what it holds after them.
    while (this.computing.size > 0) await Promise.allSettled([...this.computing]);
    // Another account, or "Leeren", "Route hierher" or a deletion while
    // waiting: the core let the route go with them or does so next in the
    // chain, nothing is left to do.
    const moved = () => epoch !== this.accountEpoch || this.loaded !== loaded;
    // A plan was asked here since the saved one was shown: perhaps while the
    // core took the new plan in, perhaps after. Either way it is a change.
    const edited = () => this.planStarts !== loaded.at;
    if (moved()) return;
    if (!edited() && record !== null) {
      // Asked without reading the plan: reading it tells the core the page
      // shows it, which it does only when it follows.
      const inCore = await api.routeLoaded();
      if (moved()) return;
      if (inCore === loaded.id && !edited()) {
        const planned = await api.routePlanned();
        if (moved()) return;
        // A plan asked meanwhile may have reached the core after the read: let go.
        if (planned !== null && planned.id === loaded.id && !edited()) {
          // A name typed and not saved stays.
          const field = $<HTMLInputElement>("route-name");
          const name = record?.name ?? loaded.name;
          this.loaded = { id: loaded.id, name, at: this.planStarts };
          this.showSaved(planned.plan, field.value !== loaded.name ? field.value : name, false);
          return;
        }
      }
    }
    // Mostly the core let it go already, or did when a plan was asked.
    if ((await api.routeLoaded()) === loaded.id) await api.routeDetach();
    if (moved()) return;
    // The core may hold a plan other than the one on screen: it plans that one again.
    if (edited()) await this.compute(false);
    if (moved()) return;
    // Together with the hint: a "Speichern" clicked before it stores a new
    // route and says so.
    this.loaded = null;
    this.host.showMessage(t(record === null ? "route.deleted_elsewhere" : "route.changed_elsewhere"));
  }

  /** The sync states of the routes, one call for the whole list; none without an account. */
  private async readStates(): Promise<SyncStates> {
    if (!this.syncing) return {};
    try {
      return await api.syncStates();
    } catch (e) {
      // Without them the list is shown all the same, only without signs.
      api.log("error", `sync states: ${isCommandError(e) ? e.code : String(e)}`);
      return {};
    }
  }

  /** Reads the saved routes and their signs and lists them. */
  private refreshList(): Promise<void> {
    const run = this.readList();
    this.newestRead = run;
    return run;
  }

  private async readList(): Promise<void> {
    const read = ++this.listReads;
    const states = this.readStates();
    let records: RouteRecord[] | null = null;
    try {
      records = await api.routesList();
    } catch (e) {
      if (read === this.listReads) this.host.showError(e);
    }
    const shownStates = await states;
    // An older answer, perhaps for the account before, must not replace a newer one.
    if (read !== this.listReads) return;
    this.records = records ?? [];
    this.listFailed = records === null;
    this.states = shownStates;
    this.renderList();
  }

  /** Selects the saved route `id` (`null`: none); the bar follows. */
  select(id: string | null): void {
    this.selected = id;
    for (const item of document.querySelectorAll<HTMLElement>("#route-list > li[data-id]")) {
      setSelected(item, item.dataset.id === id);
    }
    this.updateBar();
  }

  /**
   * Selects the saved route `id` where it stands in the list, and loads it
   * unless a route is being planned that is not saved: then "Laden" in the
   * bar is for the user to press.
   */
  async reveal(id: string): Promise<void> {
    const epoch = this.accountEpoch;
    // Another area or account was chosen while something was read.
    const left = () => !this.active || epoch !== this.accountEpoch;
    if (!this.records.some((record) => record.id === id)) await this.refreshList();
    if (left()) return;
    const record = this.records.find((one) => one.id === id);
    if (!record) return this.host.showMessage(t("error.not_found"));
    this.select(id);
    // In the middle: the bar of the selected route covers the end of the list.
    const show = () => {
      const row = rowToFocus($("route-list"), id);
      row?.scrollIntoView({ block: "center" });
      row?.focus({ preventScroll: true });
    };
    show();
    // Or another route.
    if ((await this.isUnsaved()) || left() || this.selected !== id) return;
    await this.load(record);
    // The loaded route stands above the list and moved it down.
    if (this.selected === id) show();
  }

  private renderList(): void {
    const records = this.records;
    const list = $("route-list");
    // A route gone from the list takes its selection and the bar with it.
    if (!records.some((record) => record.id === this.selected)) this.selected = null;
    if (records.length === 0) {
      const empty = document.createElement("li");
      empty.className = "empty";
      empty.textContent = t("route.empty");
      fillList(list, [empty]);
    } else {
      fillList(
        list,
        records.map((record) => {
          const ascent = record.ascent_m === null ? "" : ` · ↑ ${elevation(record.ascent_m)}`;
          const profiles = profileNames(record.profile);
          const item = listRow({
            key: record.id,
            title: record.name,
            facts: `${profiles} · ${distance(record.distance_m)}${ascent}`,
            sign: (this.syncing ? syncBadge(this.states[record.id]) : null) ?? undefined,
            selected: this.selected === record.id,
            onClick: () => this.select(this.selected === record.id ? null : record.id),
          });
          item.addEventListener("dblclick", () => void this.load(record));
          return item;
        }),
      );
    }
    this.updateBar();
  }

  /** Shows the bar of the selected route as it is listed now, or hides it. */
  private updateBar(): void {
    const record = this.records.find((one) => one.id === this.selected);
    if (!record) {
      this.selected = null;
      this.host.showBar(null);
      this.markMainAction();
      return;
    }
    this.host.showBar({
      owner: OWNER,
      key: record.id,
      title: record.name,
      note: originText(record.taken_from) ?? undefined,
      primary: { id: "load", label: t("route.load"), run: () => void this.load(record) },
      actions: [
        { id: "pack", label: t("route.pack"), run: () => this.host.openPackList(record.id, record.name) },
        { id: "send", label: t("sendTo.title"), run: () => void this.send(record.id) },
      ],
      menu: [{ id: "delete", label: t("route.delete"), danger: true, run: () => void this.remove(record) }],
    });
    this.markMainAction();
  }

  /**
   * One main action (in accent) in "Planen", by a fixed order: an open choice
   * of "Route hierher" (when it offers one; "Tippe auf den Start" does not),
   * then "Route" of an open search card, then "Laden" of
   * the selected route in the bar, then "Wegpunkte setzen". Everything below
   * the first one in sight is shown as a normal button meanwhile; nothing is
   * closed or deselected for it. Every change of these four calls this.
   */
  markMainAction(): void {
    const here = $("route-here");
    const load = this.selected !== null ? $("action-bar").querySelector<HTMLElement>('button[data-action="load"]') : null;
    const order: [HTMLElement | null, boolean][] = [
      [here.querySelector<HTMLElement>("[data-main]"), !here.hidden],
      [$("search-route"), !$("search-card").hidden],
      [load, load !== null],
      [$("route-edit"), true],
    ];
    let taken = false;
    for (const [button, open] of order) {
      if (!button) continue;
      const main: boolean = open && !taken;
      button.classList.toggle("primary", main);
      taken ||= main;
    }
  }

  /** The saved route `id`, if the list has it. */
  saved(id: string): RouteRecord | null {
    return this.records.find((record) => record.id === id) ?? null;
  }

  /** What is sent is the route as it is saved: with changes that are not, it is to be saved first. */
  private async send(id: string): Promise<void> {
    this.host.showMessage("");
    const epoch = this.accountEpoch;
    try {
      if (this.loaded?.id === id && (await this.isUnsaved())) {
        if (epoch === this.accountEpoch) this.host.showMessage(t("route.send.unsaved"));
        return;
      }
    } catch (e) {
      this.host.showError(e);
      return;
    }
    // Another account, area or route was chosen meanwhile.
    if (epoch === this.accountEpoch && this.active && this.selected === id) this.host.send(id);
  }

  /** Deletes a saved route; with an account it asks first, as it goes on all devices. */
  private async remove(record: RouteRecord): Promise<void> {
    if (this.syncing) {
      const question = t("route.delete.confirm", { name: record.name });
      const go = this.autoConfirm ? this.autoConfirm(question) : await this.host.confirm(question);
      if (!go) return;
    }
    try {
      await api.routeDelete(record.id);
    } catch (e) {
      this.host.showError(e);
      return;
    }
    // The core lets it go too: "Speichern" stores a new route.
    if (this.loaded?.id === record.id) {
      this.loaded = null;
      this.op++;
    }
    await this.refreshList();
  }
}

/**
 * "MTB + Wandern": the names of the profiles of a stored route ("mtb+hike"),
 * each once, in order; one this version does not know is left out.
 */
export function profileNames(stored: string): string {
  const known = stored.split("+").filter((one): one is Profile => Object.hasOwn(PROFILE_COLORS, one));
  return [...new Set(known)].map((profile) => t(`route.profile.${profile}`)).join(" + ");
}

function swatch(color: string): HTMLElement {
  const dot = document.createElement("span");
  dot.className = "swatch";
  dot.style.background = color;
  return dot;
}

/** One entry per profile that occurs in the route, in order. */
function renderLegend(target: HTMLElement, profiles: Profile[]): void {
  target.replaceChildren(
    ...[...new Set(profiles)].map((profile) => {
      const entry = document.createElement("span");
      entry.append(swatch(PROFILE_COLORS[profile]), t(`route.profile.${profile}`));
      return entry;
    }),
  );
}

/** One row per stage, only when there are several. */
function renderStages(target: HTMLElement, plan: RoutePlan): void {
  target.hidden = plan.stages.length < 2;
  if (target.hidden) {
    target.replaceChildren();
    return;
  }
  target.replaceChildren(
    ...plan.stages.map((stage, i) => {
      const row = document.createElement("li");
      const name = document.createElement("span");
      name.className = "name";
      name.append(...stage.profiles.map((profile) => swatch(PROFILE_COLORS[profile])), t("route.stage", { n: i + 1 }));
      const parts = [distance(stage.distance_m)];
      if (stage.ascent_m !== null && stage.descent_m !== null) {
        parts.push(`↑ ${elevation(stage.ascent_m)} ↓ ${elevation(stage.descent_m)}`);
      }
      if (stage.time_s !== null) parts.push(hours(stage.time_s));
      const meta = document.createElement("span");
      meta.className = "meta";
      meta.textContent = parts.join(" · ");
      row.append(name, meta);
      return row;
    }),
  );
}
