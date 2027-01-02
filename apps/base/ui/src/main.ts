/** Wires the page to the core. Rendering and input handling only. */
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { ask, open } from "@tauri-apps/plugin-dialog";
import { isPermissionGranted, requestPermission, sendNotification } from "@tauri-apps/plugin-notification";
import {
  ACTIVITIES,
  api,
  events,
  isCommandError,
  live,
  photoSearch,
  type AccountOverview,
  type Activity,
  type LatLon,
  type AirspaceCollection,
  type RecordingStatus,
  type RegionsOverview,
  type SourceStatus,
  type TrackRecord,
} from "./api";
import { dateTime, renderStats } from "./format";
import { t, translateDocument, type MessageKey } from "./i18n";
import { MapView, type BaseStyle } from "./map";
import { RegionsPanel } from "./regions";
import { RoutePanel } from "./route";
import { SearchPanel } from "./search";
import { PairingPanel } from "./pairing";
import { IncomingPanel, type MessageAction } from "./incoming";
import { autoStyle, lineInBounds, type AutoState } from "./flight-map";
import { FlightLog } from "./flight-log";
import { FlightPane } from "./flight-pane";
import { ReplayBar } from "./replay-bar";
import { SharePanel } from "./share";
import { PublishPanel } from "./publish";
import { renderLegend } from "./legend";
import { LibraryView } from "./library-view";
import { AirspacePanel, AirspacePopup } from "./airspace";
import { runDiagnostics } from "./diagnostics";
import { parentOf, Shell, START_VIEW } from "./shell";
import { NotesTab, worst, type FlushResult } from "./notes";
import { AllPhotoLabels, TourPhotoLabels } from "./photo-labels";
import { LabelRun } from "./photo-run";
import { MODEL_PROBLEMS } from "./photo-search-logic";
import { PhotoStrip } from "./photos";
import { SpeechSettings } from "./speech";
import { AccountGate, AccountPanel, askAccount } from "./account";
import { BodyForm } from "./body-form";
import { syncLine as bodySyncLine } from "./body-logic";
import { bodyWords } from "./format";
import { day, PHOTO_EXTENSIONS, ToursPanel } from "./tours";
import { beginOf } from "./tour-filter";
import { StatsView } from "./stats-view";
import { BooksView } from "./books-view";
import { CalendarView } from "./calendar-view";
import { sentence } from "./review-logic";
import { ReviewView } from "./review-view";
import { CreativeList } from "./creative-list";
import { BookSettings } from "./book-settings";
import type { WorkHost } from "./creative-work";
import { FOLDER_CODES } from "./folders-logic";
import { FoldersPage } from "./folders-view";
import { PEOPLE_CODES } from "./people-logic";
import { PeopleSettings } from "./people-settings";
import { peopleOfTourPhotos } from "./photo-people";
import { GearView } from "./gear-view";
import { MessagesView } from "./messages-view";
import { MessagePreview } from "./message-preview";
import { PointPick } from "./point-pick";
import { routeChoices, tourChoices } from "./message-choices";
import { PackListPage } from "./pack-list";
import { SyncStatusLine } from "./sync";
import { LiveMap } from "./live";
import { LivePeople } from "./live-people";
import { MapsOverview, PictureSetting, SettingsOverview } from "./settings";
import { SendTo, type Sendable } from "./send-to";
import { attachmentFacts, attachmentTitle } from "./message-attachment";
import { ATTACHMENT_ICONS } from "./icons";
import { ActionBar, closeMenu, openMenu } from "./action-bar";
import { SidebarSize } from "./sidebar-size";
import "./design/tokens.css";
import "./design/components.css";
import "./style.css";

const $ = <T extends HTMLElement>(id: string): T => document.getElementById(id) as T;

const view = new MapView("map");
new SidebarSize($("sidebar"), $("sidebar-grip"), () => view.resize());
/** The lists with a bar, by the owner the bar knows them by. */
const LISTS: Record<string, string> = { regions: "region-list", "server-only": "publish-server-only-list", routes: "route-list" };
/** The bar of the selected row of a list; `Escape` takes the selection back. */
const actionBar = new ActionBar(
  $("action-bar"),
  (owner) => {
    if (owner === "regions") regions.select(null);
    else if (owner === "server-only") publish.select(null);
    else if (owner === "routes") route.select(null);
  },
  (owner) => document.getElementById(LISTS[owner] ?? ""),
);

/** No row stays selected and no menu open where the lists are out of sight. */
function dropSelection(): void {
  closeMenu();
  regions.select(null);
  publish.select(null);
  route.select(null);
  actionBar.hide();
}

const shell = new Shell(
  (section) => {
    const area = parentOf(section);
    // First of all: the map is as it was before for the area that comes.
    leaveMessageMap();
    sendTo.leave();
    dropSelection();
    // Not on the subpage "Packliste": nothing on the map may change the route there.
    route.setActive(section === "plan");
    search.setActive(section === "plan");
    regions.setActive(section === "maps-build");
    if (section === "maps") showMapsValues();
    view.setTrackVisible(area === "tours");
    airspacePopup.hide();
    applyAutoStyle();
    photos.setActive(area === "tours");
    tourLabels.setActive(area === "tours");
    allLabels.setActive(section === "creative-models");
    notes.setActive(area === "tours");
    flightLog.setActive(area === "tours");
    flightPane.setActive(area === "tours");
    stats.setActive(area === "stats");
    gear.setActive(area === "gear");
    arrangeMain();
    packPage.setActive(section === "plan-pack");
    booksView.setActive(section);
    calendarView.setActive(section);
    reviewView.setActive(section);
    // whisper-cli may have been installed while Base runs.
    if (area === "tours" || area === "settings") speech.refresh().catch(showError);
    // The state of the server is read when it comes into sight (up to 5 s if it is away),
    // in "Einstellungen" and with the marks of the server in "Meine Karten".
    if (area === "settings" || section === "maps-regions") void publish.refreshInSight();
    if (section === "settings") void pictureSetting.refresh();
    if (section === "settings" || section === "creative-models") void bookSettings.refresh();
    foldersPage.setActive(section === "folders" ? "page" : section === "settings" ? "row" : null);
    if (section === "people" || section === "settings") peopleSettings.refresh();
    if (section === "body" || section === "account") void bodyForm.refresh();
  },
  // The account entry of the rail opens "Konto" and reads it again.
  () => {
    shell.show("account");
    void syncLine.refresh();
    void accountPanel.refresh();
  },
);

/**
 * In "Nachrichten" the conversation takes the place of the map, unless a
 * message or a person is looked at on it or a place to send is chosen; in
 * "Kreativ" an open book, calendar or review does, in "Fotos" the photos. What goes is hidden
 * first, so that the other never has only part of the height.
 */
function arrangeMain(): void {
  const open = parentOf(shell.current()) === "messages";
  const onMap = messagePreview.shown() || pointPick.shown() || liveMap.shown();
  airspacePopup.hide();
  const photosOpen = shell.current() === "photos";
  const covered = (open && !onMap) || booksView.hasPages() || calendarView.hasPages() || reviewView.covers() || photosOpen;
  if (covered) $("map-wrap").hidden = true;
  messagesView.setActive(open, onMap);
  booksView.arrange();
  calendarView.arrange();
  reviewView.arrange();
  libraryView.setActive(photosOpen);
  if (!covered) $("map-wrap").hidden = false;
}

/** Ends what shows the map in place of the conversation. */
function leaveMessageMap(): void {
  messagePreview.close();
  pointPick.close();
  liveMap.close();
}

// --- messages ---------------------------------------------------------------

/** Counts the messages, so that a button can tell if its message is still the one shown. */
let messageNumber = 0;

/** The message line. An `action` is a button after the text; it lives and dies with the message. */
function showMessage(text: string, kind: "info" | "error" = "info", action?: MessageAction): void {
  const el = $("message");
  const number = ++messageNumber;
  el.className = kind;
  if (!action) {
    el.textContent = text;
    return;
  }
  const label = document.createElement("span");
  label.textContent = text;
  const button = document.createElement("button");
  button.type = "button";
  button.textContent = action.label;
  button.addEventListener("click", () => {
    // A second click while it runs does nothing.
    if (button.disabled) return;
    button.disabled = true;
    new Promise<void>((resolve) => resolve(action.run(() => number === messageNumber)))
      .catch(showError)
      .finally(() => {
        button.disabled = false;
      });
  });
  el.replaceChildren(label, button);
}

/**
 * A notice that nobody asked for (leaving a field): it goes beside a message
 * with a button instead of replacing it, as the button may be what the user is
 * about to press. What it returns takes the notice back.
 */
function showNotice(text: string): () => void {
  const el = $("message");
  if (el.querySelector("button") === null) {
    showMessage(text);
    return takesBack();
  }
  el.querySelector(".notice")?.remove();
  const notice = document.createElement("span");
  notice.className = "notice";
  notice.textContent = ` · ${text}`;
  el.append(notice);
  return () => notice.remove();
}

/** Takes the message of now back, unless another one is there by then. */
function takesBack(): () => void {
  const number = messageNumber;
  return () => {
    if (number === messageNumber) showMessage("");
  };
}

/** Clears the message line; a message with a button stays. */
function clearMessage(): void {
  if ($("message").querySelector("button") === null) showMessage("");
}

function showError(e: unknown): void {
  showMessage(describeError(e), "error");
}

/** The text for the code of an error, if there is one; nothing is logged. */
function errorText(code: string): string | null {
  const key = `error.${code}` as MessageKey;
  return key in errorKeys ? t(key) : null;
}

/** Logs an error and returns its text for the user. */
function describeError(e: unknown): string {
  if (isCommandError(e)) {
    const key = `error.${e.code}` as MessageKey;
    const known = key in errorKeys;
    api.log("error", `${e.code}: ${e.message}`);
    // These say all there is; the core's text would add nothing for the user.
    if (PLAIN_ERRORS.has(e.code)) return [t(key), ...(e.reasons ?? []).map(sentence)].join(" ");
    return `${known ? t(key) : t("error.unknown")} (${e.message})`;
  }
  api.log("error", String(e));
  return `${t("error.unknown")} (${String(e)})`;
}

/** Errors whose text is shown without the core's message. */
const PLAIN_ERRORS = new Set<string>([
  "not_fetched_yet",
  "not_a_picture",
  "picture_tool",
  "media_file",
  "attachment_too_large",
  "attachment_not_here",
  "attachment_damaged",
  "not_a_takeover",
  "message_text",
  "no_such_contact",
  "books_left",
  "book_busy",
  "book_finished",
  "book_damaged",
  "book_newer",
  "book_empty",
  "book_flight",
  "book_tour",
  "book_pages",
  "book_pdf",
  "book_not_here",
  "book_last_photo",
  "book_last_spread",
  "book_no_other",
  "book_too_long",
  "book_photo",
  "book_photo_gone",
  "invalid",
  "calendars_left",
  "calendar_damaged",
  "calendar_newer",
  "calendar_finished",
  "calendar_no_space",
  "calendar_too_long",
  "calendar_pages",
  "calendar_changed",
  "calendar_not_here",
  "calendar_no_other",
  "calendar_crop",
  "calendar_no_proposal",
  "calendar_photo",
  "calendar_photo_gone",
  "reviews_left",
  "review_nothing",
  "review_too_long",
  "review_period",
  "review_not_here",
  "review_recorded",
  "review_only_day",
  "review_month",
  "review_finished",
  "review_no_space",
  "review_damaged",
  "review_newer",
  "review_pages",
  "review_not_in_book",
  "review_changed",
  "review_no_other",
  "review_crop",
  "review_no_proposal",
  "review_photo",
  "review_photo_gone",
  "review_no_text",
  "review_rewrite_stopped",
  "review_no_prover",
  "review_values_away",
  "account_changed",
  "days_damaged",
  "days_newer",
  "day_text",
  "day_date",
  "day_year",
  "days_too_many",
  "exists",
  "file_away",
  "file_manager",
  ...FOLDER_CODES,
  ...PEOPLE_CODES,
]);

const errorKeys: Partial<Record<MessageKey, true>> = {
  "error.not_fetched_yet": true,
  "error.file_away": true,
  "error.file_manager": true,
  "error.not_a_picture": true,
  "error.picture_tool": true,
  "error.media_file": true,
  "error.attachment_too_large": true,
  "error.attachment_not_here": true,
  "error.attachment_damaged": true,
  "error.not_a_takeover": true,
  "error.message_text": true,
  "error.no_such_contact": true,
  "error.books_left": true,
  "error.library_left": true,
  "error.person_name": true,
  "error.faces_off": true,
  "error.faces_failed": true,
  "error.faces_model_missing": true,
  "error.faces_model_broken": true,
  "error.faces_model_unreadable": true,
  "error.faces_model_download": true,
  "error.faces_model_space": true,
  "error.faces_model_write": true,
  "error.no_face": true,
  "error.no_picture": true,
  "error.photo_large": true,
  "error.faces_photo": true,
  "error.look_again": true,
  "error.too_many_photos": true,
  "error.book_busy": true,
  "error.book_finished": true,
  "error.book_damaged": true,
  "error.book_newer": true,
  "error.book_empty": true,
  "error.book_flight": true,
  "error.book_tour": true,
  "error.book_pages": true,
  "error.book_pdf": true,
  "error.book_not_here": true,
  "error.book_last_photo": true,
  "error.book_last_spread": true,
  "error.book_no_other": true,
  "error.book_too_long": true,
  "error.book_photo": true,
  "error.invalid": true,
  "error.calendars_left": true,
  "error.calendar_damaged": true,
  "error.calendar_newer": true,
  "error.calendar_finished": true,
  "error.calendar_no_space": true,
  "error.calendar_too_long": true,
  "error.calendar_pages": true,
  "error.calendar_changed": true,
  "error.calendar_not_here": true,
  "error.calendar_no_other": true,
  "error.calendar_crop": true,
  "error.calendar_no_proposal": true,
  "error.calendar_photo": true,
  "error.calendar_photo_gone": true,
  "error.reviews_left": true,
  "error.review_nothing": true,
  "error.review_too_long": true,
  "error.review_period": true,
  "error.review_not_here": true,
  "error.review_recorded": true,
  "error.review_only_day": true,
  "error.review_month": true,
  "error.review_finished": true,
  "error.review_no_space": true,
  "error.review_damaged": true,
  "error.review_newer": true,
  "error.review_pages": true,
  "error.review_not_in_book": true,
  "error.review_changed": true,
  "error.review_no_other": true,
  "error.review_crop": true,
  "error.review_no_proposal": true,
  "error.review_photo": true,
  "error.review_photo_gone": true,
  "error.review_no_text": true,
  "error.review_rewrite_stopped": true,
  "error.review_no_prover": true,
  "error.review_values_away": true,
  "error.account_changed": true,
  "error.days_damaged": true,
  "error.days_newer": true,
  "error.day_text": true,
  "error.day_date": true,
  "error.day_year": true,
  "error.days_too_many": true,
  "error.book_photo_gone": true,
  "error.exists": true,
  "error.in_data_folder": true,
  "error.busy": true,
  "error.bad_address": true,
  "error.other_account_entry": true,
  "error.not_signed_in": true,
  "error.storage": true,
  "error.gpx": true,
  "error.track": true,
  "error.location": true,
  "error.no_recording": true,
  "error.recording_active": true,
  "error.nothing_interrupted": true,
  "error.activity_required": true,
  "error.flight_activity": true,
  "error.flight_invalid": true,
  "error.flight_no_date": true,
  "error.flight_too_few_points": true,
  "error.flight_too_large": true,
  "error.flight_file": true,
  "error.flight_question_changed": true,
  "error.flight_export_folder": true,
  "error.export_failed": true,
  "error.not_found": true,
  "error.io": true,
  "error.no_catalog": true,
  "error.region_io": true,
  "error.build_prerequisites": true,
  "error.build_area": true,
  "error.build_no_extract": true,
  "error.build_index": true,
  "error.build_failed": true,
  "error.build_cancelled": true,
  "error.build_busy": true,
  "error.build_unknown_region": true,
  "error.build_io": true,
  "error.region_archive": true,
  "error.region_manifest": true,
  "error.region_download": true,
  "error.region_checksum": true,
  "error.region_unknown": true,
  "error.region_not_installed": true,
  "error.region_busy": true,
  "error.region_template": true,
  "error.publish_no_server": true,
  "error.publish_unreachable": true,
  "error.publish_not_a_server": true,
  "error.publish_wrong_key": true,
  "error.route_too_few_waypoints": true,
  "error.route_not_found": true,
  "error.routing_unavailable": true,
  "error.routing": true,
  "error.route_plan": true,
  "error.no_route_planned": true,
  "error.route_not_shown": true,
  "error.share": true,
  "error.share_off": true,
  "error.share_no_address": true,
  "error.transfer_unavailable": true,
  "error.transfer_pair_code": true,
  "error.transfer_rejected": true,
  "error.transfer_base_full": true,
  "error.transfer_internal": true,
  "error.tour_package": true,
  "error.whisper_missing": true,
  "error.whisper_model_missing": true,
  "error.media_no_audio": true,
  "error.transcribe_failed": true,
  "error.whisper_download": true,
};

/** Runs a user action and reports failures in the message line. */
function action(run: () => Promise<void>): () => void {
  return () => {
    showMessage("");
    run().catch(showError);
  };
}

// --- recording --------------------------------------------------------------

function selectedActivity(): Activity {
  return $<HTMLSelectElement>("activity").value as Activity;
}

function renderRecording(status: RecordingStatus): void {
  const { phase } = status;
  $("rec-start").hidden = phase !== "idle";
  $("rec-pause").hidden = phase !== "recording";
  $("rec-resume").hidden = phase !== "paused";
  $("rec-stop").hidden = phase === "idle";
  $<HTMLSelectElement>("activity").disabled = phase !== "idle";
  if (status.activity) $<HTMLSelectElement>("activity").value = status.activity;
  $("rec-phase").textContent = t(`recording.phase.${phase}`);
  renderStats($("live-stats"), status.stats);
  recordingRuns = phase !== "idle";
  markTools();
}

let recordingRuns = false;
let recordingInterrupted = false;

/**
 * The tools live in "Einstellungen → Erweitert"; a dot on the rail and the
 * value of the row show a recording out of sight.
 */
function markTools(): void {
  shell.setBadge("settings", recordingRuns || recordingInterrupted);
  settings.setAdvanced(
    t(
      recordingRuns
        ? "settings.advanced.recording"
        : recordingInterrupted
          ? "settings.advanced.interrupted"
          : "settings.advanced.idle",
    ),
  );
}

function renderRecovery(interrupted: TrackRecord | null): void {
  $("recovery").hidden = interrupted === null;
  recordingInterrupted = interrupted !== null;
  markTools();
  if (interrupted) {
    $("recovery-text").textContent = t("recovery.text", { date: dateTime(interrupted.created_at_ms) });
  }
}

async function loadRecordingState(): Promise<void> {
  const state = await api.recordingState();
  view.setLiveLine(state.line);
  renderRecording(state.status);
  renderRecovery(state.interrupted);
}

// --- location ---------------------------------------------------------------

function renderSourceStatus(status: SourceStatus | null): void {
  route.setSourceStatus(status);
  const text =
    status === null
      ? t("location.status.off")
      : status.state === "lost"
        ? t("location.status.lost", { reason: status.reason })
        : t(`location.status.${status.state}`);
  $("loc-status").textContent = text;
  // Stopping only makes sense while a source is running (or retrying).
  $<HTMLButtonElement>("loc-stop").disabled = status === null || status.state === "finished";
}

const gpxFilter = () => [{ name: t("dialog.gpx"), extensions: ["gpx"] }];

// --- maps -------------------------------------------------------------------

const STYLE_KEY = "outdoor.map-style";
let overview: RegionsOverview | null = null;

function selectedStyle(): BaseStyle {
  const value = $<HTMLSelectElement>("map-style").value;
  return value === "online" || value === "winter" || value === "flying" ? value : "topo";
}

const AIRSPACE_KEY = "outdoor.airspace";
const AUTO_FLYING_KEY = "outdoor.auto-flying";
let airspaceCount = 0;
let airspaceData: AirspaceCollection = { type: "FeatureCollection", features: [] };

/** Shows or hides the airspaces on the map and the note that there are none to show. */
function applyAirspaceToggle(): void {
  const on = $<HTMLInputElement>("airspace-toggle").checked;
  localStorage.setItem(AIRSPACE_KEY, String(on));
  $("airspace-none").hidden = !on || airspaceCount > 0;
  view.setAirspace(airspaceData, on);
  if (!on) airspacePopup.hide();
  renderLegend($("legend-list"), selectedStyle(), on);
}

const airspacePanel = new AirspacePanel((overview) => {
  airspaceData = overview.geojson;
  // Airspaces of the category `other` are never drawn, so they do not count here.
  airspaceCount = overview.geojson.features.filter(
    (feature) => (feature as { properties?: { category?: string } }).properties?.category !== "other",
  ).length;
  applyAirspaceToggle();
  showMapsValues();
}, showError);
const airspacePopup = new AirspacePopup($("map-wrap"));
let airspaceClicks = 0;

/** Explains the airspaces at a click on empty map, if they are shown. */
async function explainAirspaces(at: LatLon, point: { x: number; y: number }): Promise<void> {
  const request = ++airspaceClicks;
  airspacePopup.hide();
  if (!$<HTMLInputElement>("airspace-toggle").checked) return;
  const infos = await api.airspacesAt(at.lat, at.lon);
  // A newer click, or switching the airspaces off meanwhile, makes this answer obsolete.
  if (request !== airspaceClicks || !$<HTMLInputElement>("airspace-toggle").checked) return;
  airspacePopup.show(point, infos, tours.selected()?.record.activity === "flight");
}

/** Applies the shown base map; the offline style depends on what is installed. Only a hand change is stored. */
function applyStyle(byHand = false, automatic = false): void {
  const base = selectedStyle();
  if (byHand) localStorage.setItem(STYLE_KEY, base);
  $("slope-controls").hidden = base !== "winter";
  renderLegend($("legend-list"), base, $<HTMLInputElement>("airspace-toggle").checked);
  view.setBaseStyle(base, overview).catch(showError);
  if (!automatic && base !== "online" && overview && overview.installed_bounds === null) showMessage(t("maps.no_region"));
}

let autoState: AutoState = { saved: null };
/** The flight whose style the user set by hand; no automatic switch until another is selected. */
let handLockedId: string | null = null;
let areaSelecting = false;

/** Shows the flight map while a flight is on the map, and brings the style back afterwards. */
function applyAutoStyle(): void {
  const detail = tours.selected();
  const flight = detail !== null && detail.record.activity === "flight" ? detail : null;
  if (flight !== null && flight.record.id === handLockedId) return;
  const result = autoStyle(autoState, {
    enabled: $<HTMLInputElement>("auto-flying").checked,
    current: selectedStyle(),
    flightShown: flight !== null && shell.current() === "tours",
    inRegions: flight !== null && lineInBounds(flight.line, overview?.installed_bounds ?? null),
    areaSelection: areaSelecting,
  });
  autoState = result.state;
  if (result.style !== null) {
    $<HTMLSelectElement>("map-style").value = result.style;
    applyStyle(false, true);
  }
}

/** The user changed the style: their choice counts, and the automatic switch steps back. */
function changeStyleByHand(): void {
  autoState = { saved: null };
  const detail = tours.selected();
  if (detail !== null && detail.record.activity === "flight" && shell.current() === "tours") handLockedId = detail.record.id;
  applyStyle(true);
}

/** The map style chosen before the area selection switched to the online map. */
let styleBeforeSelection: BaseStyle | null = null;

const mapsOverview = new MapsOverview({ open: (section) => shell.show(section) });

/** The values of the rows of "Karten". */
function showMapsValues(): void {
  mapsOverview.set("regions", regions.summary());
  const building = regions.buildingName();
  mapsOverview.set("build", building === null ? t("maps.row.build.idle") : t("maps.row.build.running", { name: building }));
  mapsOverview.set("airspace", airspacePanel.summary());
}

const regions = new RegionsPanel(view, {
  onOverview: (next) => {
    showMapsValues();
    // A region shown or hidden inside the bounds of another changes neither bounds nor elevation.
    const shownRegions = (o: RegionsOverview | null) =>
      JSON.stringify(o?.regions.filter((r) => r.installed_version !== null && r.enabled).map((r) => r.id));
    const changed =
      JSON.stringify(next.installed_bounds) !== JSON.stringify(overview?.installed_bounds) ||
      JSON.stringify(next.dem_regions) !== JSON.stringify(overview?.dem_regions) ||
      shownRegions(next) !== shownRegions(overview);
    const first = overview === null;
    // What the server has is compared with the installed versions.
    const installed = (o: RegionsOverview | null) =>
      JSON.stringify(o?.regions.filter((r) => r.installed_version !== null).map((r) => [r.id, r.installed_version]));
    const versionsChanged = !first && installed(next) !== installed(overview);
    overview = next;
    if (changed) flightPane.regionsChanged();
    if (versionsChanged) void publish.refresh();
    $("about-attribution").replaceChildren(
      ...next.attribution.map((line) => {
        const item = document.createElement("li");
        item.textContent = line;
        return item;
      }),
    );
    // Reload the offline style when regions were added or removed.
    if (first || (changed && selectedStyle() !== "online")) applyStyle();
    if (changed) applyAutoStyle();
  },
  showRegion: (region) => view.showBounds(region.bbox),
  // Outside the installed regions the offline styles show nothing to choose from.
  useOnlineMap: (on) => {
    areaSelecting = on;
    const select = $<HTMLSelectElement>("map-style");
    if (on && styleBeforeSelection === null) {
      styleBeforeSelection = selectedStyle();
      if (styleBeforeSelection === "online") return;
      select.value = "online";
      applyStyle();
    } else if (!on && styleBeforeSelection !== null) {
      const previous = styleBeforeSelection;
      styleBeforeSelection = null;
      if (select.value === "online" && previous !== "online") {
        select.value = previous;
        applyStyle();
      }
    }
    if (!on) applyAutoStyle();
  },
  showMessage: (text) => showMessage(text),
  showError,
  showBar: (content) => {
    if (content === null) {
      actionBar.hide("regions");
      return;
    }
    // One list of the page has a selection at a time.
    publish.select(null);
    actionBar.show(content);
  },
  opened: (section) => shell.show(section),
});

const route = new RoutePanel(view, {
  showMessage: (text) => showMessage(text),
  showError,
  routeHereDone: () => search.routeDone(),
  showBar: (content) => {
    if (content === null) {
      actionBar.hide("routes");
      return;
    }
    actionBar.show(content);
  },
  confirm: (text) => ask(text, { kind: "warning" }),
  openPackList: (id, name) => {
    shell.show("plan-pack");
    void packPage.open(id, name);
  },
  send: (id) => sendTo.open({ kind: "route", id }),
});
const search = new SearchPanel(view, {
  routeHere: (hit) => void route.routeHere({ lat: hit.lat, lon: hit.lon }),
  selectionCleared: () => route.cancelRouteHere(),
  cardToggled: () => route.markMainAction(),
  send: (point) => sendTo.open({ kind: "point", point }),
  showError,
});
/** The paired devices, for the line of the share under "Verbindungen". */
let pairedDevices = 0;
const pairing = new PairingPanel({
  showMessage: (text) => showMessage(text),
  showError,
  confirm: (text) => ask(text, { kind: "warning" }),
  ensureSharing: () => share.turnOn(),
  devicesChanged: (count) => {
    pairedDevices = count;
    showConnections();
  },
});
const share = new SharePanel({ showMessage, showError, connectionChanged: () => showConnections() }, pairing);
const publish = new PublishPanel({
  connectionChanged: () => showConnections(),
  changed: () => regions.redraw(),
  progressed: (id) => regions.onPublishProgress(id),
  showBar: (content) => {
    if (content === null) {
      actionBar.hide("server-only");
      return;
    }
    regions.select(null);
    actionBar.show(content);
  },
  confirm: (text) => ask(text, { kind: "warning" }),
  showError,
  openSignIn: (mode) => void accountGate.open(mode),
});
regions.publish = publish;
const tours = new ToursPanel(view, {
  showMessage: (text) => showMessage(text),
  messageText: () => $("message").textContent ?? "",
  // The sign-in page covers the message line, which is cleared once somebody signed in.
  tellAtSignIn: (text) => {
    const shown = accountGate.shown();
    if (shown) accountGate.tell(text);
    return shown;
  },
  showError,
  showNotice,
  clearMessage,
  describeError,
  confirm: (text) => ask(text, { kind: "warning" }),
  gpxActivity: selectedActivity,
  // Declared further down; asked only once the page runs.
  saveNotes: async () => (await notes.flush(NOTE_SAVE_WAIT_MS)) === "saved",
  send: (id) => sendTo.open({ kind: "tour", id }),
  makeBook: (ids) => booksView.openNew(ids),
  countsChanged: () => void stats.refresh(),
  openBody: () => openBody(),
});
let selectedId: string | null = null;
tours.onSelect((detail) => {
  const id = detail?.record.id ?? null;
  if (id !== selectedId) handLockedId = null;
  selectedId = id;
  applyAutoStyle();
});
const flightLog = new FlightLog(tours, { showMessage, showNotice, clearMessage, showError, describeError });
const photos = new PhotoStrip(view, tours, {
  showMessage: (text) => showMessage(text),
  showError,
  send: (id) => sendTo.open({ kind: "photo", id }),
});
const labelRun = new LabelRun(photoSearch);
const tourPeople = peopleOfTourPhotos({ store: (face, run) => libraryView.people.storeOf(face, run), showError });
photos.onPicture((image) => tourPeople.picture(image));
// After the photos: it counts those they show.
const tourLabels = new TourPhotoLabels(tours, photos, labelRun, {
  large: (photo) => tourPeople.of(photo),
  openSettings: () => shell.show("creative-models"),
  showMessage: (text) => showMessage(text),
  showError,
});
const allLabels = new AllPhotoLabels(labelRun, showError);
// After the photos: their `Escape` and arrows come first.
const replayBar = new ReplayBar(view);
const flightPane = new FlightPane(view, tours, photos, {
  replay: replayBar,
  regions: () => ({ bounds: overview?.installed_bounds ?? null, hasDem: (overview?.dem_regions.length ?? 0) > 0 }),
  showMessage: (text, kind) => showMessage(text, kind),
  showError,
});
const speech = new SpeechSettings({
  showMessage: (text) => showMessage(text),
  showError,
  stateChanged: (text) => settings.setSpeech(text),
});
const notes = new NotesTab(view, tours, speech, { showMessage: (text) => showMessage(text), showNotice, showError });
view.onEmptyClick((at, point) => void explainAirspaces(at, point).catch(showError));
view.onStyleChange(() => airspacePopup.hide());
// The window is placed in pixels, so it must not stay when the map moves.
view.onOtherMove(() => airspacePopup.hide());

const incoming = new IncomingPanel(tours, {
  showMessage,
  showError,
  errorText,
  showTours: () => shell.show("tours"),
  // The questions stand above the list and above an open tour alike: nothing needs to close first.
  revealFlightQuestion: (recording) => flightLog.revealQuestion(recording),
  // A name that was typed is saved first; if that fails nothing is opened.
  saveNote: async () => {
    // Its error is shown by then.
    if (!(await tours.commitName())) return "refused";
    return worst(await Promise.all([notes.flush(NOTE_SAVE_WAIT_MS), flightLog.flush(NOTE_SAVE_WAIT_MS)]));
  },
});

/** Counts the clicks on records: a later click, or leaving the page meanwhile, makes an earlier one void. */
let recordClicks = 0;

/** A record opens its tour or flight in "Touren", as "Anzeigen" of a received one does. */
function openRecord(id: string, flight: boolean): Promise<void> {
  const click = ++recordClicks;
  return incoming.open(id, () => click === recordClicks && shell.current() === "stats", flight);
}

const stats = new StatsView({
  openTour: (id) => openRecord(id, false),
  openFlight: (id) => openRecord(id, true),
  showError,
  tourDay: (id) => {
    const item = tours.item(id);
    return item ? day(beginOf(item)) : null;
  },
});
const gear = new GearView({
  showError,
  showMessage: (text) => showMessage(text),
  confirm: (text) => ask(text, { kind: "warning" }),
});
/** What books, calendars and reviews need of the page. */
const workHost: WorkHost = {
  show: (section) => shell.show(section),
  current: () => shell.current(),
  showMessage: (text, kind) => showMessage(text, kind),
  tell: (text, action) => {
    if ($("message").querySelector("button") !== null) return showNotice(text);
    showMessage(text, "info", action);
    return takesBack();
  },
  showError,
  confirm: (text) => ask(text, { kind: "warning" }),
  arrange: arrangeMain,
};
/** Books, calendars and reviews in one list; one at a time is made. */
const creativeList = new CreativeList((made) => {
  shell.setBadge("creative", made !== null, made === null ? "" : t(`${made.many}.badge`));
  booksView.setMaking(made !== null);
  reviewView.setBusy(creativeList.whyBusy());
});
const booksView = new BooksView(creativeList, {
  ...workHost,
  describeError,
  choices: () => tourChoices((item) => tours.titleOfItem(item)),
  // Read by the page at the start, but maybe not yet.
  regions: async () => overview ?? (await api.regionsOverview()),
  labels: labelRun,
});
const calendarView = new CalendarView(creativeList, { ...workHost, describeError });
const reviewView = new ReviewView(creativeList, {
  ...workHost,
  describeError,
  sportOf: (tour) => tours.item(tour)?.record.activity ?? null,
  titleOf: (tour) => tours.titleOf(tour),
  changeSports: async (ids, sport) => (await tours.changeSports(ids, sport)).changed.length > 0,
  checkTours: (back) => {
    shell.show("tours");
    tours.checkFrom({ label: t("reviews.list.check.back"), back }).catch(showError);
  },
});
/** Whether the system refused notices in this session: then it is not asked again. */
let noticesRefused = false;
/** A notice of the system; if the system refuses, nothing happens. */
async function notify(title: string, body: string): Promise<void> {
  if (noticesRefused) return;
  try {
    const granted = (await isPermissionGranted()) || (await requestPermission()) === "granted";
    if (granted) sendNotification({ title, body });
    else noticesRefused = true;
  } catch (e) {
    void api.log("info", `notification: ${String(e)}`);
  }
}
/** "Route hierher" to a place someone sent. */
function routeToPoint(at: LatLon): void {
  shell.show("plan");
  route.routeHere(at).catch(showError);
}

/** "Öffnen": an own tour or route made from a message, where it lives. */
async function revealTaken(kind: "tour" | "route", id: string): Promise<void> {
  if (kind === "route") {
    shell.show("plan");
    await route.reveal(id);
    return;
  }
  const click = ++recordClicks;
  if (!tours.knows(id)) await tours.refresh();
  await incoming.open(id, () => click === recordClicks && shell.current() === "messages");
}

const messagesView = new MessagesView({
  showError,
  showMessage: (text) => showMessage(text),
  clearMessage,
  confirm: (text) => ask(text, { kind: "warning" }),
  setCount: (text) => shell.setCount("messages", text),
  notify: (title, body) => void notify(title, body),
  look: (message, name) => void messagePreview.open(message, name),
  pickPoint: (send, cancelled) => {
    // Also one still being read: it would open over the choice.
    messagePreview.close();
    pointPick.open(send, cancelled);
  },
  leaveMap: leaveMessageMap,
  live: (peer) => livePeople.of(peer),
  lookLive: (peer) => {
    leaveMessageMap();
    liveMap.look(peer);
  },
  threadRead: (thread) => messagePreview.follow(thread),
  routeHere: routeToPoint,
  reveal: (kind, id) => void revealTaken(kind, id).catch(showError),
  // The lists read it like something a round brought.
  takenOver: (kind, id) => {
    if (kind === "route") void route.synced([id]);
    else syncedTours = syncedTours.then(() => tours.synced([id])).catch(showError);
  },
  pickPicture: async () => {
    const path = await open({ multiple: false, filters: [{ name: t("dialog.images"), extensions: PHOTO_EXTENSIONS }] });
    return typeof path === "string" ? path : null;
  },
  choices: (kind) => (kind === "route" ? routeChoices() : tourChoices((item) => tours.titleOfItem(item))),
});
const messagePreview = new MessagePreview(view, {
  arrange: arrangeMain,
  takeOver: (message) => messagesView.takeOver(message),
  routeHere: routeToPoint,
  closed: (message) => messagesView.focusLook(message),
  showError,
});
const pointPick = new PointPick(view, { arrange: arrangeMain });
const liveMap = new LiveMap(view, {
  arrange: arrangeMain,
  routeHere: routeToPoint,
  closed: () => messagesView.focusLive(),
});
const livePeople = new LivePeople({
  positions: live.positions,
  watch: live.watch,
  changed: (people) => {
    liveMap.show(people);
    messagesView.showLive();
  },
  showError,
});

/** The name and the facts of what is to be sent, as its message will show them. */
function describeToSend(what: Sendable): { title: string; facts: string } | null {
  if (what.kind === "photo") return photos.describe(what.id);
  if (what.kind === "point") {
    const place = { kind: "point" as const, ...what.point };
    return { title: attachmentTitle(place), facts: attachmentFacts(place) };
  }
  // What the file of a message would add to the facts.
  const rest = { file: "here" as const, taken: null };
  if (what.kind === "route") {
    const record = route.saved(what.id);
    if (!record) return null;
    const { name, profile, distance_m, ascent_m } = record;
    return { title: name, facts: attachmentFacts({ kind: "route", name, profile, distance_m, ascent_m, ...rest }) };
  }
  const detail = tours.selected();
  if (detail?.record.id !== what.id) return null;
  const { name, activity, started_at_ms, stats } = detail.record;
  const parts = detail.media.length;
  const photoCount = detail.media.filter(({ record }) => record.kind === "photo").length;
  const counts = { photos: photoCount, notes: parts - photoCount, parts, parts_here: parts, missing: 0, can_add: 0 };
  const tour = { kind: "tour" as const, name, activity, started_at_ms, stats, ...counts, ...rest };
  return { title: tours.titleOf(what.id) ?? attachmentTitle(tour), facts: attachmentFacts(tour) };
}

const sendTo = new SendTo({
  signedIn: () => signedIn,
  describe: describeToSend,
  sent: () => void messagesView.refresh(),
  showMessage: (text) => showMessage(text),
  showError,
  clearMessage,
  describeError,
});

/** A click with the right button on the map: what to do with the place. */
view.onContextMenu((at, point) => {
  airspacePopup.hide();
  openMenu(
    view.map.getCanvas(),
    [
      { id: "route", label: t("messages.routeHere"), icon: ATTACHMENT_ICONS.route, run: () => routeToPoint(at) },
      {
        id: "send",
        label: t("map.menu.send"),
        icon: ATTACHMENT_ICONS.point,
        run: () => sendTo.open({ kind: "point", point: { ...at, name: t("messages.point.unnamed"), address: null } }),
      },
    ],
    undefined,
    { id: "map-context-menu", point },
  );
});
// The place under the menu goes with the map.
view.map.on("movestart", () => closeMenu(view.map.getCanvas()));

const packPage = new PackListPage({
  showError,
  confirm: (text) => ask(text, { kind: "warning" }),
  // Only from the packing list: a route deleted meanwhile, or another account, while another area is open stays there.
  leave: () => {
    if (shell.current() === "plan-pack") shell.show("plan");
  },
  openGear: () => shell.show("gear"),
});

// --- settings ---------------------------------------------------------------

const settings = new SettingsOverview({
  open: (section) => {
    // Without an account there is nothing under "Konto": the server offers to sign in.
    if (section === "account" && !signedIn) {
      shell.show("connections");
      return;
    }
    shell.show(section);
    if (section === "account") void syncLine.refresh();
  },
});
const bookSettings = new BookSettings({
  showError,
  modelsThere: () => labelRun.solved(MODEL_PROBLEMS),
  stateChanged: (text) => settings.setCreative(text),
});
const foldersPage = new FoldersPage({
  showError,
  showMessage: (text) => showMessage(text),
  clearMessage,
  confirm: (text) => ask(text, { kind: "warning" }),
  chooseFolder: () => open({ directory: true, multiple: false }),
  stateChanged: (text) => settings.setFolders(text),
});
const peopleSettings = new PeopleSettings({
  showError,
  showMessage: (text) => showMessage(text),
  clearMessage,
  confirm: (text) => ask(text, { kind: "warning" }),
  stateChanged: (text) => settings.setPeople(text),
  forgotten: () => {
    libraryView.peopleForgotten();
    tourPeople.reset();
    tourLabels.peopleReset();
  },
});
const libraryView = new LibraryView(labelRun, {
  addFolder: () => foldersPage.add(),
  confirm: (text) => ask(text, { kind: "warning" }),
  openSettings: () => shell.show("creative-models"),
  openTour: (tour, media) => {
    shell.show("tours");
    tourLabels.openFresh({ media, tour });
  },
  tourName: (tour) => tours.titleOf(tour),
  personsChanged: () => tourLabels.personsChanged(),
  clearMessage,
  showError,
});
const pictureSetting = new PictureSetting(showError);
/** Whether an account is open; "Konto" has a section only then. */
let signedIn = false;

// --- body data --------------------------------------------------------------

const bodyForm = new BodyForm({
  showError,
  stateChanged: (state) => {
    bodyRow =
      state === null ? "" : state.complete ? bodySyncLine(state.sync, bodyWords()).text : t("settings.body.none");
    settings.setBody(!signedIn, bodyRow);
  },
});
/** What the row "Körperdaten" says. */
let bodyRow = "";
/** Whose body data the block shows: the open account, `""` for the computer without one, `null` for none yet. */
let bodyOwner: string | null = null;

/**
 * The body data stand on "Konto" with an account, else on their own page under
 * "Einstellungen". Another account (or none) closes the block and reads it anew.
 */
function placeBody(overview: AccountOverview): void {
  const owner = signedIn ? (overview.current?.user_id ?? "") : overview.state === "no_accounts" ? "" : null;
  bodyForm.mount(signedIn ? $("account-body") : $("body-page"), !signedIn);
  settings.setBody(!signedIn, bodyRow);
  if (shell.current() === "body" && signedIn) shell.show("settings");
  if (owner !== bodyOwner) {
    bodyOwner = owner;
    bodyForm.reset();
  }
  void bodyForm.refresh();
}

/** "Körperdaten fehlen" at a tour: where they are entered. */
function openBody(): void {
  if (signedIn) {
    shell.show("account");
    void syncLine.refresh();
    void accountPanel.refresh();
  } else {
    shell.show("body");
  }
  bodyForm.focus();
}

/** Who is signed in, in the row "Konto", at the foot of the rail and under the name of a tour. */
function showAccountRow(overview: AccountOverview): void {
  signedIn = overview.state === "signed_in" && overview.current !== null;
  settings.setAccount(signedIn ? (overview.current?.display ?? "") : "");
  shell.setAccount(signedIn ? (overview.current?.display ?? "") : null);
  tours.setPerson(signedIn ? (overview.current?.display ?? null) : null);
  placeBody(overview);
}

/** The two connections, on their cards and in the overview. */
function showConnections(): void {
  const shared = share.connectionState(pairedDevices);
  $("share-state").textContent = shared.text;
  $("share-state").dataset.state = shared.state;
  settings.setConnections(publish.connectionState(), shared);
}

// --- accounts ---------------------------------------------------------------

const accountGate = new AccountGate({
  serverChanged: () => void publish.refresh(),
  unlocked: (how, user) => accountPanel.setUnlocked(how, user),
});
const accountPanel = new AccountPanel({
  lock: () => lockAccount().catch(showError),
  // Whatever fails here goes with the account.
  save: () => flushAll(CLOSE_WAIT_MS).then(
    () => undefined,
    (e) => api.log("error", `removing: ${String(e)}`),
  ),
  removedWith: (e) => {
    const text = describeError(e);
    // `account-changed` clears the messages and may still be on its way.
    if (signedIn) removalFailed = text;
    else tellRemoval(text);
  },
});
/** What went wrong at the removal of an account, until the page shows that it is gone. */
let removalFailed: string | null = null;

/** Where it is seen: the sign-in page covers the message line while other accounts are left. */
function tellRemoval(text: string): void {
  if (accountGate.shown()) accountGate.tell(text);
  else showMessage(text, "error");
}

const syncLine = new SyncStatusLine($("account-sync"));

/** The account whose synchronisation the page shows; `null` while none is open. */
function syncedAccount(overview: AccountOverview): string | null {
  return overview.state === "signed_in" ? (overview.current?.user_id ?? null) : null;
}

/** Tours that a round took from the server, one batch after the other. */
let syncedTours: Promise<void> = Promise.resolve();

/**
 * Whose entries the page shows changed (`account-changed`): the sign-in page
 * comes or goes first, then everything of the last account is reloaded or
 * closed, so that nothing of it stays in sight.
 */
async function accountChanged(overview: AccountOverview): Promise<void> {
  accountGate.apply(overview);
  accountPanel.apply(overview);
  showAccountRow(overview);
  publish.setNoAccount(overview.state === "no_accounts");
  syncLine.setAccount(syncedAccount(overview));
  tours.setAccount(syncedAccount(overview));
  route.setSyncing(syncedAccount(overview) !== null);
  // What a round of the last account took is not shown for this one.
  syncedTours = Promise.resolve();
  // A message may name a tour of the last account, and its button would open it.
  showMessage("");
  if (removalFailed !== null && !signedIn) tellRemoval(removalFailed);
  removalFailed = null;
  airspacePopup.hide();
  dropSelection();
  // The statistics of the last account go at once; `refresh` below loads this one's.
  stats.reset();
  gear.reset();
  packPage.reset();
  booksView.reset();
  calendarView.reset();
  reviewView.reset();
  labelRun.reset();
  foldersPage.reset();
  peopleSettings.reset();
  tourPeople.reset();
  photos.reset();
  tourLabels.peopleReset();
  libraryView.reset();
  // Selection and drafts of the last account go; the list of this one is read below.
  messagesView.reset(overview.state === "signed_in" && overview.current !== null);
  // Nor anybody who sends the live position to the last account.
  livePeople.reset(overview.state === "signed_in" && overview.current !== null);
  void livePeople.refresh();
  sendTo.close();
  accountGate.takeFocus();
  if (shell.current() === "account" && overview.state !== "signed_in") shell.show("settings");
  const reloads = [tours.accountChanged(), route.accountChanged(), incoming.accountChanged(), pairing.accountChanged()];
  for (const result of await Promise.allSettled(reloads)) {
    if (result.status === "rejected") showError(result.reason);
  }
  // The tours of the new account may still need their values; the run reports with `stats:changed`.
  api.refreshTourValues().catch(showError);
  await Promise.all([stats.refresh(), gear.refresh(), messagesView.refresh(), booksView.refresh(), calendarView.refresh(), reviewView.refresh()]);
}

/** How often the accounts are read at start before the sign-in page says it failed. */
const ACCOUNT_READS = 3;
const ACCOUNT_READ_PAUSE_MS = 500;

/**
 * Reads whose entries the page may show. Until that is known, nothing behind
 * the sign-in page is usable: after a few failed tries it says so and offers
 * to try again.
 */
async function loadAccounts(): Promise<void> {
  for (let read = 1; ; read++) {
    try {
      const accounts = await api.accountOverview();
      accountGate.apply(accounts);
      accountPanel.apply(accounts);
      showAccountRow(accounts);
      publish.setNoAccount(accounts.state === "no_accounts");
      syncLine.setAccount(syncedAccount(accounts));
      tours.setAccount(syncedAccount(accounts));
      route.setSyncing(syncedAccount(accounts) !== null);
      // The counter on the rail shows from the start, whatever area is open.
      messagesView.reset(signedIn);
      void messagesView.refresh();
      livePeople.reset(signedIn);
      void livePeople.refresh();
      booksView.refresh().catch(showError);
      calendarView.refresh().catch(showError);
      reviewView.refresh().catch(showError);
      return;
    } catch (e) {
      if (read >= ACCOUNT_READS) {
        api.log("error", `accounts: ${isCommandError(e) ? e.code : String(e)}`);
        accountGate.unavailable(loadAccounts);
        return;
      }
      await new Promise((resolve) => setTimeout(resolve, ACCOUNT_READ_PAUSE_MS));
    }
  }
}

/** `newEdits()` when "Abmelden" stopped because of a failed save. */
let lockWarnedAt: number | null = null;

/**
 * "Abmelden": asks before a planned route that is not saved is dropped, saves
 * what the page still holds back as closing does, then locks. If a save
 * fails, nothing is locked once; the next try locks unless there was a new edit.
 */
async function lockAccount(): Promise<void> {
  let unsaved = true;
  try {
    unsaved = await route.isUnsaved();
  } catch (e) {
    api.log("error", `locking: ${String(e)}`);
  }
  if (unsaved && !(await askAccount(t("account.route_unsaved"), t("account.lock")))) return;
  const { result, unsaved: failed, times } = await flushAll(CLOSE_WAIT_MS);
  if (result === "saved") lockWarnedAt = null;
  if (result === "failed" && lockWarnedAt !== newEdits()) {
    lockWarnedAt = newEdits();
    const parts = failed ? [t("account.lock_failed")] : [];
    if (times.length > 0) parts.push(t("account.lock_times", { names: times.join(", ") }));
    showMessage(parts.join(" "), "error");
    return;
  }
  try {
    await api.accountLock();
  } catch (e) {
    showMessage(isCommandError(e) && e.code === "busy" ? t("error.busy") : describeError(e), "error");
  }
}

// --- closing ----------------------------------------------------------------

/** How long closing waits for everything being saved; shorter than the limit for the answer in close.rs. */
const CLOSE_WAIT_MS = 3000;
/** How long "Anzeigen" waits for open notes and flights to be saved; the same as closing. */
const NOTE_SAVE_WAIT_MS = CLOSE_WAIT_MS;
/** `newEdits()` when the window stayed open because of a failed save. */
let warnedAt: number | null = null;

/** All edits of notes, flights, names, texts of books and reviews, titles of calendars and words in the lists of reviews. */
const newEdits = () =>
  notes.newEdits() + flightLog.newEdits() + tours.newEdits() + booksView.newEdits() + calendarView.newEdits() + reviewView.newEdits();

/** Like `NotesTab.flush`, for the names. */
function flushNames(timeoutMs: number): Promise<FlushResult> {
  let timer: number | undefined;
  const timeout = new Promise<FlushResult>((resolve) => {
    timer = window.setTimeout(() => resolve("timeout"), timeoutMs);
  });
  const done = tours.saveNames().then((saved): FlushResult => (saved ? "saved" : "failed"));
  return Promise.race([done, timeout]).finally(() => window.clearTimeout(timer));
}

/**
 * Saves notes, flights, names, texts of books and changes of calendars and reviews, all at the same time, before the window
 * closes. If that fails, the window stays open once; the next try closes it,
 * unless there was a new edit, which may fail as well, or everything was saved
 * in between. Times typed for a flight but not set count like a failed save,
 * but only here: "Anzeigen" does not wait for them. Should this page hang,
 * close.rs closes the window without an answer.
 */
async function watchClose(): Promise<void> {
  await events.onCloseRequest((request) => void answerClose(request).catch(showError));
  await api.closeWatched();
}

/**
 * Saves notes, flights, names, texts of books and changes of calendars and reviews, all at the same time, each waiting at most
 * `timeoutMs`; also tells the flights whose typed times are not set. `result`
 * counts those times as a failed save, `unsaved` does not.
 */
async function flushAll(timeoutMs: number): Promise<{ result: FlushResult; unsaved: boolean; times: string[] }> {
  const flushes = [
    () => notes.flush(timeoutMs),
    () => flightLog.flush(timeoutMs),
    () => flushNames(timeoutMs),
    () => booksView.flush(timeoutMs),
    () => calendarView.flush(timeoutMs),
    () => reviewView.flush(timeoutMs),
  ];
  // At the same time as the saves: all have the same limit.
  const checked = flightLog.unappliedTimes(timeoutMs).catch((e) => {
    api.log("error", `closing: ${String(e)}`);
    return [];
  });
  const results = await Promise.all(
    flushes.map(async (flush): Promise<FlushResult> => {
      try {
        return await flush();
      } catch (e) {
        // An error here must not keep the window open, nor keep the others from being saved.
        api.log("error", `closing: ${String(e)}`);
        return "timeout";
      }
    }),
  );
  const times = await checked;
  const unsaved = worst(results) === "failed";
  if (times.length > 0) results.push("failed");
  return { result: worst(results), unsaved, times };
}

async function answerClose(request: number): Promise<void> {
  const { result, unsaved, times } = await flushAll(CLOSE_WAIT_MS);
  if (result === "saved") warnedAt = null;
  const keep = result === "failed" && warnedAt !== newEdits();
  // The answer comes first: however long the message is read, the page does not count as hung.
  const answered = api.closeAnswer(request, keep);
  if (keep) {
    warnedAt = newEdits();
    const parts = unsaved ? [t("close.failed")] : [];
    if (times.length > 0) parts.push(t("close.times", { names: times.join(", ") }));
    showMessage(parts.join(" "), "error");
    $("message").scrollIntoView({ block: "nearest" });
  }
  await answered;
}

// --- wiring -----------------------------------------------------------------

function fillSelect(select: HTMLSelectElement, options: [string, string][]): void {
  select.replaceChildren(
    ...options.map(([value, label]) => {
      const option = document.createElement("option");
      option.value = value;
      option.textContent = label;
      return option;
    }),
  );
}

async function start(): Promise<void> {
  // First of all: a code of an earlier load of the page is closed. Nothing
  // before this can fail or wait, and the pairing button is still hidden.
  await pairing.start();
  translateDocument();
  // Show a section at once, so that a failure further down still leaves a usable panel.
  shell.show(START_VIEW);
  await watchClose();
  // Before anything shows entries: nobody signed in, the sign-in page covers them.
  await events.onAccountChanged((overview) => void accountChanged(overview).catch(showError));
  // Before the accounts are read, as that reads the messages and begins to look
  // for live positions: an event nobody listens to yet is lost, and it is not
  // repeated. Also out of sight: the counter on the rail and the notice of the system.
  await events.onSyncMessages(() => void messagesView.synced());
  await events.onLivePositions(() => void livePeople.refresh());
  await events.onBooksProgress((running) => booksView.progress(running));
  await events.onBooksChanged(() => void booksView.refresh().catch(showError));
  await events.onCalendarsProgress((running) => calendarView.progress(running));
  await events.onCalendarsChanged(() => void calendarView.refresh().catch(showError));
  await events.onReviewsProgress((running) => reviewView.progress(running));
  await events.onReviewsChanged(() => void reviewView.refresh().catch(showError));
  await events.onFolderReading((told) => {
    foldersPage.told(told);
    libraryView.told(told);
    if ("over" in told) photos.lookAtFolders();
  });
  await events.onFacesRun((state) => {
    tourPeople.facesTold(state);
    tourLabels.facesTold(state);
    peopleSettings.told(state);
    libraryView.facesTold(state);
    if (state.running === null && state.model !== "loading") photos.lookAtFolders();
  });
  await events.onPhotoLabels((progress) => labelRun.told(progress));
  await loadAccounts();
  fillSelect(
    $<HTMLSelectElement>("activity"),
    ACTIVITIES.map((a) => [a, t(`activity.${a}`)]),
  );
  fillSelect(
    $<HTMLSelectElement>("loc-speed"),
    ["1", "5", "20", "100"].map((s) => [s, `${s}×`]),
  );
  $<HTMLSelectElement>("loc-speed").value = "20";
  renderSourceStatus(null);
  fillSelect($<HTMLSelectElement>("map-style"), [
    ["topo", t("maps.style.topo")],
    ["winter", t("maps.style.winter")],
    ["flying", t("maps.style.flying")],
    ["online", t("maps.style.online")],
  ]);
  const savedStyle = localStorage.getItem(STYLE_KEY);
  $<HTMLSelectElement>("map-style").value = savedStyle === "online" || savedStyle === "winter" || savedStyle === "flying" ? savedStyle : "topo";
  $<HTMLInputElement>("slope-opacity").addEventListener("input", (e) => {
    view.setSlopeOpacity(Number((e.target as HTMLInputElement).value) / 100);
  });
  $<HTMLSelectElement>("map-style").addEventListener("change", changeStyleByHand);
  $<HTMLInputElement>("airspace-toggle").checked = localStorage.getItem(AIRSPACE_KEY) === "true";
  $<HTMLInputElement>("airspace-toggle").addEventListener("change", applyAirspaceToggle);
  $("airspace-load").addEventListener("click", () => shell.show("maps-airspace"));
  $<HTMLInputElement>("auto-flying").checked = localStorage.getItem(AUTO_FLYING_KEY) !== "false";
  $<HTMLInputElement>("auto-flying").addEventListener("change", (e) => {
    localStorage.setItem(AUTO_FLYING_KEY, String((e.target as HTMLInputElement).checked));
    applyAutoStyle();
  });
  airspacePanel.refresh().catch(showError);

  window.addEventListener("error", (e) => api.log("error", `${e.message} (${e.filename}:${e.lineno})`));
  window.addEventListener("unhandledrejection", (e) => api.log("error", `unhandled: ${String(e.reason)}`));
  view.map.on("error", (e) => api.log("error", `map: ${e.error?.message ?? String(e)}`));

  await events.onFix((fix) => {
    view.showPosition(fix);
    route.setPosition(fix);
  });
  await events.onRecording((status) => {
    view.appendLive(status.appended);
    renderRecording(status);
  });
  await events.onSourceStatus(renderSourceStatus);
  await events.onError((message) => showMessage(message, "error"));
  await events.onRegionProgress((progress) => regions.onProgress(progress));
  await events.onSyncStatus((status) => {
    syncLine.apply(status);
    // A round ended: what it sent shows in the signs of the list.
    if (status.phase !== "running") {
      tours.refreshStates();
      route.refreshStates();
      void stats.refresh();
      // What the round learnt about the server shows where its state is in sight.
      if (parentOf(shell.current()) === "settings" || shell.current() === "maps-regions") void publish.refresh();
    }
  });
  await events.onSyncTours((tracks) => {
    syncedTours = syncedTours.then(() => tours.synced(tracks)).catch(showError);
    libraryView.toursChanged();
  });
  // A tour from the phone brings its photos along.
  await events.onTransfer((event) => {
    if (event.kind === "received") libraryView.toursChanged();
  });
  await events.onSyncRoutes((routes) => {
    // The panel handles them one after the other, and "Speichern" waits for them.
    void route.synced(routes);
    // The sports of the open route may have changed, or it is gone.
    packPage.routesSynced(routes);
  });
  // Only what is in sight reads again; the rest reads when it comes into sight.
  await events.onSyncPack(() => {
    if (parentOf(shell.current()) === "gear") void gear.refresh();
    packPage.synced();
  });
  // The block and the energy of the tours loaded, whether in sight or not; the statistics if in sight.
  await events.onBodyChanged(() => {
    void bodyForm.refresh();
    void stats.refresh();
    tours.reloadLoaded().catch(showError);
  });
  await events.onBuildProgress((progress) => regions.onBuildProgress(progress));
  // Values computed in the background: also the energy of the tours loaded, which may wait for them.
  await events.onStatsChanged(() => {
    void stats.refresh();
    tours.reloadLoaded().catch(showError);
  });

  $("rec-start").addEventListener(
    "click",
    action(async () => {
      view.setLiveLine([]);
      renderRecording(await api.recordingStart(selectedActivity()));
      // Starting anew finishes an interrupted recording; it is a track now.
      renderRecovery(null);
      await tours.refresh();
    }),
  );
  $("rec-pause").addEventListener("click", action(async () => renderRecording(await api.recordingPause())));
  $("rec-resume").addEventListener("click", action(async () => renderRecording(await api.recordingResume())));
  $("rec-stop").addEventListener(
    "click",
    action(async () => {
      const record = await api.recordingStop();
      view.setLiveLine([]);
      await tours.refresh();
      if (record) {
        showMessage(t("recording.saved"));
        await tours.select(record.id);
        shell.show("tours");
      } else {
        showMessage(t("recording.discarded"));
      }
    }),
  );

  $("recovery-continue").addEventListener(
    "click",
    action(async () => {
      const state = await api.recordingContinueInterrupted();
      view.setLiveLine(state.line);
      renderRecording(state.status);
      renderRecovery(null);
    }),
  );
  $("recovery-finish").addEventListener(
    "click",
    action(async () => {
      const record = await api.recordingFinishInterrupted();
      renderRecovery(null);
      await tours.refresh();
      if (record) {
        await tours.select(record.id);
        shell.show("tours");
      }
    }),
  );

  $("loc-replay").addEventListener(
    "click",
    action(async () => {
      const path = await open({ multiple: false, filters: gpxFilter() });
      if (typeof path !== "string") return;
      await api.locationStartReplay(path, Number($<HTMLSelectElement>("loc-speed").value));
    }),
  );
  $("loc-gpsd").addEventListener("click", action(() => api.locationStartGpsd()));
  $("loc-stop").addEventListener(
    "click",
    action(async () => {
      await api.locationStop();
      renderSourceStatus(null);
    }),
  );
  $<HTMLInputElement>("follow").addEventListener("change", (e) => {
    view.followPosition = (e.target as HTMLInputElement).checked;
  });

  // Files dropped on the window belong to "Touren" only.
  await getCurrentWebview().onDragDropEvent((e) => {
    const drop = e.payload;
    // Nothing goes in behind the sign-in page.
    if (accountGate.shown()) return;
    if (drop.type === "drop" && shell.current() === "tours") action(() => tours.importPaths(drop.paths))();
  });

  const initial = await regions.refresh();
  if (initial?.installed_bounds) view.showBounds(initial.installed_bounds);
  await route.start();
  search.start();
  await share.listen();
  await share.refresh();
  await publish.listen();
  // Asking the server may take a few seconds; nothing waits for it.
  void publish.refresh();
  await speech.start();
  await loadRecordingState();
  await tours.refresh();
  await incoming.start();
  await runDiagnostics(view, route, tours, notes, pairing, flightLog, regions, airspacePanel, publish, gear, packPage, messagesView, replayBar, bodyForm, booksView, foldersPage, libraryView, peopleSettings, calendarView, reviewView);
}

start().catch(showError);
