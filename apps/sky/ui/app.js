// The user interface. It only displays what Rust reports and passes on what the user
// taps; filter, tone and track live in Rust and keep running while this page is paused
// (screen locked).

"use strict";

// Collected for the smoke test (see smoke.rs), which reports them.
window.scriptErrors = [];
window.addEventListener("error", (event) => window.scriptErrors.push(String(event.message)));
window.addEventListener("unhandledrejection", (event) =>
  window.scriptErrors.push(String(event.reason)),
);
// What the thermal assistant showed during the flight: set by render and renderThermal,
// never reset (the smoke test reports it once at the end). `tilesHidden`: the tiles of
// speed, course and glide ratio were really hidden behind the circle picture on the
// instruments page; `tilesBack`: after the hold they were back in place of the picture;
// `mapPoints` and `dots` are the most thermal points on the map and dots in the picture
// seen at once.
const thermalSeen = {
  view: false,
  shift: false,
  centred: false,
  hold: false,
  back: false,
  tilesHidden: false,
  tilesBack: false,
  mapPoints: 0,
  dots: 0,
};
// What the thermal points showed during the flight, for the smoke test as `thermalSeen`,
// but collected only while the smoke test runs (smoke.rs sets `window.smokeTest`):
// `next` ("Thermik …" stood in the assist row), `cycle` (its „⇄“ was visible while the
// row could show "Thermik"), the most markers on the map at once, the ring around the
// chosen point, every point the engine chose (`status.thermal.next`, as [latitude,
// longitude], each once) before the first thermal of the flight was noted and after
// (`thermalNoted` stays true once one was), with the layer of the flight, and what the
// smoke test's taps on the row and its switching off showed (`clicks`, `off`, set by
// smoke.rs).
const hotspotSeen = {
  next: false,
  cycle: false,
  markers: 0,
  ring: false,
  thermalNoted: false,
  chosenBefore: [],
  chosen: [],
  layer: null,
  clicks: null,
  off: null,
};

const invoke = window.__TAURI__.core.invoke;
const $ = (id) => document.getElementById(id);

// The icons of the shared set (design/icons.json) go where the page names them.
for (const slot of document.querySelectorAll("[data-icon]")) {
  slot.innerHTML = ZgIcons.svg(slot.dataset.icon, 20);
}

let running = false;
let testTone = null;
let testAlert = null; // warning sound under test: "near", "alarm" or null
let settings = null;
let activePage = "instruments";
// The 3D replay of the saved flight (see its section further down).
/** The flight shown on the map (as in the flight list), or null. */
let savedFlight = null;
/** The open `Replay`, or null. */
let replayView = null;
/** `{ prepare, SPEEDS, DEFAULT_SPEED }` of the core once loaded. */
let replayCore = null;
/** Counts the openings: a later one, or closing meanwhile, makes an earlier one void. */
let replayRequest = 0;
/** Set while the thumb is on the time slider: its value is the user's then. */
let replayDragging = false;
let refusalTimer = null;

// ---- Formatting (units are converted here only; Rust works in SI) ----

const number = (value, digits = 0) =>
  value === null || value === undefined ? "–" : value.toFixed(digits);

// Typographic minus, and never "-0.0".
function signed(value, digits = 1) {
  if (value === null || value === undefined) return "–";
  const rounded = Number(value.toFixed(digits));
  return (rounded > 0 ? "+" : rounded < 0 ? "−" : "") + Math.abs(rounded).toFixed(digits);
}

const COMPASS = ["N", "NO", "O", "SO", "S", "SW", "W", "NW"];
const compass = (degrees) => COMPASS[Math.round(degrees / 45) % 8];

// ---- Pages ----

// The subpages of the settings, in the order of their rows: row `settings-<name>`,
// page `sub-<name>`.
const SETTINGS_PAGES = [
  "account", "connections", "vario", "warning", "takeoff", "assistant", "maps", "thermal", "airspace",
  "sensors",
];

/** The settings show their overview (`null`) or exactly one of SETTINGS_PAGES. */
function showSettings(sub) {
  $("settings-home").hidden = sub !== null;
  for (const name of SETTINGS_PAGES) $("sub-" + name).hidden = sub !== name;
  if (sub === null) {
    // A subpage starts closed again: its address fields and armed buttons.
    $("server-address").hidden = true;
    $("base-address").hidden = true;
    showRowValues();
  }
  if (sub === "assistant") showHotspotInfo();
  $("page-settings").scrollTop = 0;
  window.scrollTo(0, 0);
}

// What the rows of the overview need that no other variable holds.
let offlineVariant = null; // "flying" or "topo", as Rust says
let airspaceFileList = null; // the files of the last reading

/** The current values under the titles of the overview's rows. */
function showRowValues() {
  const values = SkyLogic.rowValues({
    settings,
    warning: warningSettings,
    mapStyle: offlineVariant,
    mapLook,
    regions: regionList.regions,
    thermal: thermalSettings,
    airspaceFiles: airspaceFileList,
  });
  for (const [name, text] of Object.entries(values)) {
    $(`settings-${name}-value`).textContent = text;
  }
}

function showPage(name) {
  // The replay belongs to the map page.
  if (name !== "map") closeReplay();
  activePage = name;
  for (const page of document.querySelectorAll(".page")) {
    page.classList.toggle("active", page.id === "page-" + name);
  }
  for (const tab of document.querySelectorAll("#tabs button")) {
    tab.classList.toggle("active", tab.dataset.page === name);
  }
  if (name === "map") {
    FlightMap.show();
    // Regions copied in meanwhile show up when the map is opened.
    updateMapStyle();
    refreshHotspotsInView();
  }
  if (name === "settings") {
    showSettings(null);
    loadAccount();
    updateMapStyle();
    refreshRegions();
    // Files copied in meanwhile are read.
    loadAirspaces();
    showThermalSize();
  }
  if (name === "flights") {
    // The list, like the settings show their overview.
    showFlightStats(false);
    loadFlights();
    refreshTransfers();
  }
}

for (const tab of document.querySelectorAll("#tabs button")) {
  tab.addEventListener("click", () => showPage(tab.dataset.page));
}

// ---- Instruments ----

// Full deflection of the bar, in m/s.
const BAR_RANGE = 5;

// Expected longest normal pause per sensor; anything above is highlighted.
const sensorRows = [
  ["Beschleunigung", "accel", 0.5],
  ["Luftdruck", "pressure", 3],
  ["GPS", "gps", 3],
];

function render(status) {
  const climb = status?.climbRateMps ?? null;
  const climbThreshold = settings?.climbThresholdMps ?? 0.2;
  const sinkThreshold = settings?.sinkThresholdMps ?? -2.5;
  // Same thresholds as the tone: green while it beeps, red while the sink tone sounds.
  const state = climb === null ? "" : climb >= climbThreshold ? "up" : climb <= sinkThreshold ? "down" : "";

  $("climb").textContent = signed(climb);
  $("climb").className = state;

  const fill = $("bar-fill");
  const deflection = climb === null ? 0 : Math.min(Math.abs(climb) / BAR_RANGE, 1);
  fill.className = climb !== null && climb < 0 ? "down" : "up";
  fill.style.height = (deflection * 50).toFixed(1) + "%";

  $("altitude").textContent = number(status?.altitudeM);
  const fix = status?.fix;
  $("speed").textContent = fix?.groundSpeedMps == null ? "–" : (fix.groundSpeedMps * 3.6).toFixed(0);
  $("course").textContent = fix?.courseDeg == null ? "–" : fix.courseDeg.toFixed(0) + "°";
  $("course-label").textContent = fix?.courseDeg == null ? "Kurs" : "Kurs " + compass(fix.courseDeg);

  $("map-climb").textContent = signed(climb);
  $("map-altitude").textContent = number(status?.altitudeM);
  if (fix) lastFix = { latitude: fix.latitudeDeg, longitude: fix.longitudeDeg };
  if (fix) FlightMap.setPosition(fix.latitudeDeg, fix.longitudeDeg, fix.courseDeg ?? null);

  renderGlide(status?.glideRatio ?? null);
  renderWind(status?.wind ?? null);
  FlightMap.setLanding(status?.landing ?? null);
  lastLanding = status?.landing ?? null;
  lastCourseFix = fix ?? null;

  renderRecording(status?.recording ?? null, status?.flight ?? null);
  renderWarnings(status?.airspaceWarnings ?? []);
  if (activePage === "settings" && !$("sub-sensors").hidden) renderSensors(status);

  // The thermal assistant last: nothing of it can keep an airspace warning from showing.
  renderThermal(status?.thermal ?? null);
  renderThermalPoints(status?.thermal?.thermals ?? []);
  showAssist();
  thermalSeen.back ||= $("assist").dataset.kind === "back";
  thermalSeen.mapPoints = Math.max(thermalSeen.mapPoints, FlightMap.thermalPointCount());
  renderHotspots(status);
  if (window.smokeTest) noteHotspotsSeen(status?.thermal ?? null);
}

/** Fills `hotspotSeen` from a status's thermal assistant and the page as it is now. */
function noteHotspotsSeen(thermal) {
  const next = thermal?.next;
  // A latch: thermals leave the list after 30 min, the flight still had one.
  hotspotSeen.thermalNoted ||= (thermal?.thermals ?? []).length > 0;
  const chosen = hotspotSeen.thermalNoted ? hotspotSeen.chosen : hotspotSeen.chosenBefore;
  if (next && !chosen.some(([lat, lon]) => lat === next.latitudeDeg && lon === next.longitudeDeg)) {
    chosen.push([next.latitudeDeg, next.longitudeDeg]);
  }
  if (thermal?.hotspotLayer) hotspotSeen.layer = thermal.hotspotLayer;
  hotspotSeen.next ||= $("assist").dataset.kind === "next";
  // Only while "Thermik" is one of the lines (back and landing alone show „⇄“ too).
  // `offsetParent` is null while the instruments page is hidden; asked only until seen.
  hotspotSeen.cycle ||= SkyLogic.assistKinds(assistState()).includes("next") &&
    !$("assist-cycle").hidden && $("assist-cycle").offsetParent !== null;
  hotspotSeen.markers = Math.max(hotspotSeen.markers, FlightMap.hotspotCount());
  hotspotSeen.ring ||= FlightMap.hotspotChosenShown();
}

// ---- Assist row ----
//
// One line of fixed height between the vario and the tiles. It shows the most important
// of a missing permission, an interrupted recording, the thermal assistant and the
// landing point (SkyLogic.assistLine). The long boxes below the tiles say the same in
// full, but only on the ground: in flight the tiles keep their place.

let lastPermissions = null; // the answer of "permissions", or null
let interruptedShown = false; // the last recording ended unexpectedly, not yet dismissed
let lastLanding = null; // the landing point of the last status, or null
let lastCourseFix = null; // the fix of the last status, or null
let lastThermal = null; // the thermal assistant of the last status (`status.thermal`), or null

// The pilot's pick among "Bart", "Thermik" and the landing point (a tap on the row), or
// null for the first one there is; and the noted thermals at the time of the tap (a new
// thermal drops the pick, see SkyLogic.keepAssistPick).
let assistPick = null;
let assistPickedAt = null;

/** What SkyLogic needs to work out the row, with the pick as it stands. */
function assistState() {
  return {
    permission: lastPermissions,
    interrupted: interruptedShown,
    landing: lastLanding,
    fix: lastCourseFix,
    thermal: lastThermal,
    pick: assistPick,
  };
}

function showAssist() {
  // The pick holds only while its line exists and no new thermal was noted.
  assistPick = SkyLogic.keepAssistPick(
    assistPick,
    SkyLogic.assistKinds(assistState()),
    SkyLogic.notedThermalsKey(lastThermal?.thermals),
    assistPickedAt,
  );
  const line = SkyLogic.assistLine(assistState());
  const row = $("assist");
  // Called five times a second: touch the page only when something changed.
  const shown = JSON.stringify(line);
  if (row.dataset.shown !== shown) {
    row.dataset.shown = shown;
    row.dataset.kind = line.kind;
    $("assist-text").textContent = line.text;
    $("assist-button").hidden = line.button === null;
    $("assist-button").textContent = line.button ?? "";
    $("assist-arrow").hidden = line.arrowDeg === null;
    $("assist-arrow").style.transform = line.arrowDeg === null ? "" : `rotate(${line.arrowDeg}deg)`;
    $("assist-cycle").hidden = !line.cycle;
    // A control only while a tap changes something; otherwise plain text again.
    if (line.cycle) {
      row.setAttribute("role", "button");
      row.tabIndex = 0;
      row.setAttribute("aria-label", `${line.text}. Tippen zeigt die nächste Anzeige.`);
    } else {
      row.removeAttribute("role");
      row.removeAttribute("tabindex");
      row.removeAttribute("aria-label");
    }
  }
  $("interrupted").hidden = running || !interruptedShown;
  $("permissions").hidden = running || $("permission-problems").childElementCount === 0;
}

/** One tap on the row: the next of "Bart", "Thermik" and landing point; nothing if there is only one. */
function cycleAssist() {
  const next = SkyLogic.nextAssistPick(SkyLogic.assistKinds(assistState()), $("assist").dataset.kind);
  if (next === null) return;
  assistPick = next;
  assistPickedAt = SkyLogic.notedThermalsKey(lastThermal?.thermals);
  showAssist();
}

// The whole row is the tap target (gloves); its button keeps doing only what it does.
$("assist").addEventListener("click", (event) => {
  if (event.target.closest("#assist-button")) return;
  cycleAssist();
});
$("assist").addEventListener("keydown", (event) => {
  if (event.target !== $("assist") || (event.key !== "Enter" && event.key !== " ")) return;
  event.preventDefault();
  cycleAssist();
});

$("assist-button").addEventListener("click", () => {
  if ($("assist").dataset.kind === "interrupted") {
    hideInterrupted();
  } else {
    invoke("open_settings").catch((error) => console.warn("open_settings", error));
  }
});

// ---- Thermal assistant: the circle picture ----
//
// While Rust reports a view of the last circle, the picture takes the place of the tiles
// speed, course and glide ratio. Rust says what to show and when; here it is only drawn.

// The picture's coordinates: viewBox "0 0 200 200" of #circle-view.
const CIRCLE_SIZE = 200;
// The arrow head in picture units: length along the arrow, half of its width.
const ARROW_HEAD_LENGTH = 18;
const ARROW_HEAD_HALF_WIDTH = 10;
// The own position: a triangle pointing up (the direction of flight), picture units.
const OWN_HALF_WIDTH = 8;
const OWN_HEIGHT = 18;

let shownRadius = null; // the smoothed radius of the picture in metres; null while hidden

const svgNumber = (value) => value.toFixed(1);
const svgPoints = (corners) => corners.map((corner) => corner.map(svgNumber).join(",")).join(" ");

/** The SVG content of a picture from SkyLogic.circlePicture. Numbers only, no text. */
function circleMarkup(picture) {
  const parts = picture.dots.map(
    (dot) =>
      `<circle class="dot${dot.hollow ? " hollow" : ""}" cx="${svgNumber(dot.x)}" ` +
      `cy="${svgNumber(dot.y)}" r="${svgNumber(dot.r)}"/>`,
  );
  const arrow = picture.arrow;
  if (arrow) {
    const length = Math.hypot(arrow.x2 - arrow.x1, arrow.y2 - arrow.y1);
    if (length > 1) {
      // Unit vector along the arrow and across it; a short arrow is only its head.
      const ux = (arrow.x2 - arrow.x1) / length;
      const uy = (arrow.y2 - arrow.y1) / length;
      const head = Math.min(ARROW_HEAD_LENGTH, length);
      const baseX = arrow.x2 - ux * head;
      const baseY = arrow.y2 - uy * head;
      if (length > head) {
        parts.push(
          `<line class="shift" x1="${svgNumber(arrow.x1)}" y1="${svgNumber(arrow.y1)}" ` +
            `x2="${svgNumber(baseX)}" y2="${svgNumber(baseY)}"/>`,
        );
      }
      const corners = [
        [arrow.x2, arrow.y2],
        [baseX - uy * ARROW_HEAD_HALF_WIDTH, baseY + ux * ARROW_HEAD_HALF_WIDTH],
        [baseX + uy * ARROW_HEAD_HALF_WIDTH, baseY - ux * ARROW_HEAD_HALF_WIDTH],
      ];
      parts.push(`<polygon class="shift-head" points="${svgPoints(corners)}"/>`);
    }
  }
  const middle = CIRCLE_SIZE / 2;
  parts.push(`<circle class="middle" cx="${middle}" cy="${middle}" r="4"/>`);
  const own = picture.own;
  if (own) {
    const corners = [
      [own.x, own.y - OWN_HEIGHT / 2],
      [own.x + OWN_HALF_WIDTH, own.y + OWN_HEIGHT / 2],
      [own.x - OWN_HALF_WIDTH, own.y + OWN_HEIGHT / 2],
    ];
    parts.push(`<polygon class="own" points="${svgPoints(corners)}"/>`);
  }
  return parts.join("");
}

let thermalPointsKey = ""; // what the map shows, see SkyLogic.thermalPointsKey

/** Sets the thermal points of the flight on the map, but only when something visible changed. */
function renderThermalPoints(points) {
  const key = SkyLogic.thermalPointsKey(points);
  if (key === thermalPointsKey) return;
  thermalPointsKey = key;
  FlightMap.setThermals(points);
}

/** For the smoke test: the circle picture stands in the place of three tiles, altitude and wind stay. */
function tilesHiddenByCircle() {
  const tiles = document.querySelector("#page-instruments .tiles");
  const shown = (element) => element.offsetParent !== null;
  return (
    tiles.classList.contains("circling") &&
    [...tiles.querySelectorAll(".not-circling")].every((tile) => !shown(tile)) &&
    shown($("altitude").parentElement) &&
    shown($("wind").parentElement) &&
    // An <svg> has no offsetParent: it is displayed when it takes up room.
    $("circle-view").getBoundingClientRect().height > 0
  );
}

/**
 * For the smoke test: the picture is gone and the three tiles are back. On the instruments
 * page by the layout; on another page (the flight leaves its thermal while the smoke test
 * looks at the map) the page is not laid out, and WebKitGTK then even reports a stale
 * computed `display: none` for the tiles, so there only the state can tell: no `circling`
 * class (the one rule that hides them) and no `hidden` tile.
 */
function tilesBackAfterCircle() {
  const tiles = document.querySelector("#page-instruments .tiles");
  const back = [...tiles.querySelectorAll(".not-circling")];
  const state =
    $("circle-view").hasAttribute("hidden") &&
    !tiles.classList.contains("circling") &&
    !$("instruments-main").classList.contains("circling") &&
    back.every((tile) => !tile.hidden);
  if (!state || activePage !== "instruments") return state;
  return back.every((tile) => tile.offsetParent !== null);
}

/** The thermal assistant of a status (`status.thermal`): shows or hides the circle picture. */
function renderThermal(thermal) {
  lastThermal = thermal ?? null;
  const view = lastThermal?.view ?? null;
  const svg = $("circle-view");
  const visible = view !== null;
  // An <svg> has no `hidden` property (only HTML elements do): use the attribute.
  if (svg.hasAttribute("hidden") === visible) {
    svg.toggleAttribute("hidden", !visible);
    document.querySelector("#page-instruments .tiles").classList.toggle("circling", visible);
    $("instruments-main").classList.toggle("circling", visible);
  }
  if (!visible) {
    shownRadius = null;
    if (thermalSeen.hold && !thermalSeen.tilesBack) thermalSeen.tilesBack = tilesBackAfterCircle();
    return;
  }
  if (Number.isFinite(view.radiusM)) shownRadius = SkyLogic.smoothRadius(shownRadius, view.radiusM);
  const picture = SkyLogic.circlePicture(view, CIRCLE_SIZE, shownRadius);
  thermalSeen.view = true;
  thermalSeen.shift ||= view.advice === "shift";
  thermalSeen.centred ||= view.advice === "centred";
  thermalSeen.hold ||= view.circling === false;
  thermalSeen.dots = Math.max(thermalSeen.dots, picture.dots.length);
  // Reads the layout, so only until it was seen once, and only where it can be seen.
  if (!thermalSeen.tilesHidden && activePage === "instruments") {
    thermalSeen.tilesHidden = tilesHiddenByCircle();
  }
  const markup = circleMarkup(picture);
  // Called five times a second: touch the page only when the picture changed.
  if (svg.dataset.shown !== markup) {
    svg.dataset.shown = markup;
    svg.innerHTML = markup;
  }
}

// ---- Glide ratio and wind (estimated in Rust; shown here) ----

// Glide ratio over ground, one decimal; very flat glides are capped.
const glideText = (ratio) => (ratio >= 40 ? ">40" : ratio.toFixed(1).replace(".", ","));

function renderGlide(ratio) {
  // Hidden while circling, climbing or without a valid window (Rust sends null).
  $("map-glide").hidden = ratio === null;
  const text = ratio === null ? "–" : glideText(ratio);
  $("map-glide-value").textContent = ratio === null ? "" : text;
  $("glide").textContent = text;
}

// Below this the direction means little: show "< 5" km/h and no arrow.
const CALM_MPS = 1.4;

function renderWind(wind) {
  $("wind-box").hidden = wind === null;
  if (wind === null) {
    $("wind").textContent = "–";
    $("wind-label").textContent = "Wind km/h";
    return;
  }
  const calm = wind.speedMps < CALM_MPS;
  const speed = calm ? "< 5" : String(Math.round(wind.speedMps * 3.6));
  const filled = Math.max(0, Math.min(3, wind.stars));
  const stars = "★".repeat(filled) + "☆".repeat(3 - filled);
  // An SVG element has no `hidden` property, so set the attribute itself.
  $("wind-arrow").toggleAttribute("hidden", calm);
  // The arrow points where the wind blows to, like a wind sock.
  $("wind-arrow-turn").setAttribute("transform", `rotate(${(wind.fromDeg + 180) % 360} 20 20)`);
  $("wind-speed").textContent = speed;
  $("wind-stars").textContent = stars;
  $("wind").textContent = speed;
  $("wind-label").textContent = calm ? "Wind km/h " + stars : "Wind aus " + compass(wind.fromDeg) + " " + stars;
}

// ---- Airspace warnings (decided in Rust; shown here) ----

const distance = (metres) =>
  metres >= 1000 ? (metres / 1000).toFixed(1).replace(".", ",") + " km" : Math.round(metres) + " m";

function warningDetail(warning) {
  const horizontal = warning.horizontalM;
  const inside = horizontal <= 0 && warning.verticalSide === "between";
  if (inside) return `Im Luftraum (${warning.lower} bis ${warning.upper})`;
  const parts = [horizontal <= 0 ? "Darunter oder darüber" : distance(horizontal) + " entfernt"];
  if (warning.verticalSide === "below") {
    parts.push(`${Math.round(warning.verticalM)} m unter ${warning.lower}`);
  } else if (warning.verticalSide === "above") {
    parts.push(`${Math.round(warning.verticalM)} m über ${warning.upper}`);
  } else {
    parts.push(`${warning.lower} bis ${warning.upper}`);
  }
  if (warning.entryInS > 0) parts.push(`Einflug in ${Math.round(warning.entryInS)} s`);
  return parts.join(" · ");
}

function renderWarnings(warnings) {
  FlightMap.setWarnings(warnings);
  const banner = $("warning");
  const first = warnings[0];
  banner.hidden = !first;
  // Room to scroll the page content out from under the banner.
  document.body.classList.toggle("warning", Boolean(first));
  if (!first) return;
  const kind = AIRSPACE_CATEGORIES.find(([category]) => category === first.category);
  const name = first.name || "(ohne Namen)";
  // "CTR München" needs no "CTR" in front.
  const prefix = kind && !name.toUpperCase().includes(kind[1].toUpperCase()) ? kind[1] + " " : "";
  $("warning-title").textContent = prefix + name;
  $("warning-detail").textContent = warningDetail(first);
  $("warning-more").textContent = warnings.length > 1 ? `+${warnings.length - 1} weitere` : "";
  banner.classList.toggle("alarm", first.level === "alarm");
  banner.classList.toggle("acknowledged", first.acknowledged);
  const button = $("warning-acknowledge");
  // Alarms cannot be silenced; Rust would ignore it anyway.
  button.hidden = first.level === "alarm" || first.acknowledged;
  button.dataset.index = first.index;
}

$("warning-acknowledge").addEventListener("click", () => {
  const index = Number($("warning-acknowledge").dataset.index);
  invoke("acknowledge_warning", { index }).catch((error) => console.warn(error));
});

let warningSettings = null;

const warningInputs = [
  ["set-warn-horizontal", "out-warn-horizontal", "horizontalM", (v) => distance(v)],
  ["set-warn-vertical", "out-warn-vertical", "verticalM", (v) => Math.round(v) + " m"],
  ["set-warn-lookahead", "out-warn-lookahead", "lookaheadS", (v) => Math.round(v) + " s"],
  ["set-warn-volume", "out-warn-volume", "volume", (v) => Math.round(v * 100) + " %"],
];

function showWarningSettings() {
  if (!warningSettings) return;
  for (const [input, output, field, format] of warningInputs) {
    $(input).value = warningSettings[field];
    $(output).textContent = format(warningSettings[field]);
  }
  const enabled = $("warning-enabled");
  enabled.classList.toggle("on", warningSettings.enabled);
  enabled.textContent = warningSettings.enabled ? "Warnung an" : "Warnung aus";
  showRowValues();
  $("warning-categories").replaceChildren(
    ...AIRSPACE_CATEGORIES.map(([category, label]) => {
      const button = document.createElement("button");
      button.className = "button";
      button.textContent = label;
      const on = warningSettings.categories.includes(category);
      button.classList.toggle("on", on);
      button.addEventListener("click", () => {
        const categories = on
          ? warningSettings.categories.filter((name) => name !== category)
          : warningSettings.categories.concat([category]);
        applyWarningSettings({ ...warningSettings, categories });
      });
      return button;
    }),
  );
}

async function applyWarningSettings(changed) {
  try {
    await invoke("set_warning_settings", { settings: changed });
    warningSettings = changed;
    $("warning-message").textContent = "";
  } catch (error) {
    $("warning-message").textContent = "Nicht übernommen: " + error;
  }
  showWarningSettings();
}

for (const [input, output, field, format] of warningInputs) {
  $(input).addEventListener("input", () => {
    $(output).textContent = format(Number($(input).value));
  });
  $(input).addEventListener("change", () => {
    applyWarningSettings({ ...warningSettings, [field]: Number($(input).value) });
  });
}

$("warning-enabled").addEventListener("click", () => {
  applyWarningSettings({ ...warningSettings, enabled: !warningSettings.enabled });
});

$("reset-warning").addEventListener("click", async () => {
  applyWarningSettings(await invoke("default_warning_settings"));
});

let recordingFile = null;
// Last flight phase from Rust, for the desktop self-test's report.
let lastFlight = null;

// The flight phase comes from the takeoff and landing detection in Rust.
function renderRecording(recording, flight) {
  const element = $("recording");
  // Only a flight in the air has a file name; the session before it has none.
  recordingFile = running ? (recording?.fileName ?? null) : null;
  lastFlight = flight;
  element.className = recording?.error ? "bad" : "";
  const seconds = Math.floor(flight?.flightS ?? 0);
  if (!running || !recording) {
    element.textContent = "";
  } else if (recording.error) {
    element.textContent = "Aufzeichnung: Speichern fehlgeschlagen – " + recording.error;
  } else if (recording.fixCount === 0) {
    element.textContent = "Aufzeichnung: warte auf GPS";
  } else if (flight?.phase === "airborne") {
    element.textContent = `● In der Luft · ${duration(seconds)}`;
  } else if (flight?.phase === "landed") {
    element.textContent = `Gelandet · Flugzeit ${duration(seconds)}`;
  } else {
    element.textContent = "Bereit · wartet auf Start";
  }
}

// Seconds as "1:05 h" or "12:07 min".
function duration(seconds) {
  const two = (n) => String(n).padStart(2, "0");
  const h = Math.floor(seconds / 3600);
  const m = Math.floor((seconds % 3600) / 60);
  return h > 0 ? `${h}:${two(m)} h` : `${m}:${two(seconds % 60)} min`;
}

function renderSensors(status) {
  $("sensors").innerHTML = sensorRows
    .map(([label, key, limit]) => {
      const stats = status?.[key];
      if (!stats) return `<tr><td>${label}</td><td colspan="4">–</td></tr>`;
      const stale = stats.ageS == null || stats.ageS > limit;
      const gap = stats.longestGapS > limit;
      return `<tr>
        <td>${label}</td>
        <td>${stats.total}</td>
        <td>${stats.rateHz.toFixed(1)}</td>
        <td class="${stale ? "bad" : ""}">${number(stats.ageS, 1)}</td>
        <td class="${gap ? "bad" : ""}">${stats.longestGapS.toFixed(2)}</td>
      </tr>`;
    })
    .join("");

  if (status) {
    const log = $("log");
    const atBottom = log.scrollTop + log.clientHeight >= log.scrollHeight - 4;
    log.textContent = status.summaries.join("\n");
    if (atBottom) log.scrollTop = log.scrollHeight;
  }
}

// ---- Start / stop ----

function setRunning(value) {
  running = value;
  // No replay while the vario runs: the live map comes back.
  if (running) closeReplay();
  $("toggle").textContent = running ? "Stopp" : "Start";
  $("toggle").classList.toggle("primary", !running);
  $("tone-climb").disabled = !running;
  $("tone-sink").disabled = !running;
  $("alert-near").disabled = !running;
  $("alert-alarm").disabled = !running;
  showSendState();
  showAssist();
  if (!running) {
    testTone = null;
    showTestTone();
    testAlert = null;
    showTestAlert();
  }
}

async function toggle() {
  $("toggle").disabled = true;
  try {
    if (running) {
      await invoke("stop");
      setRunning(false);
      $("info").textContent = "gestoppt";
      if (activePage === "flights") loadFlights();
      // The new flight goes to the account at once.
      syncRound(true);
    } else {
      const info = await invoke("start");
      FlightMap.clearTrack();
      // A new start is the answer to the note about the last recording.
      interruptedShown = false;
      setRunning(true);
      const s = info.sensors;
      $("info").textContent = s.native
        ? `Barometer: ${s.altimeter ? "ja" : "NEIN"} · Bewegung: ${s.motion ? "ja" : "NEIN"} · ` +
          `Standort: ${s.locationAuthorization}\nAudio-Session: ${s.audioSession} · Ton: ${info.audio}`
        : `Simulierter Flug (kein Gerät) · Ton: ${info.audio}`;
    }
  } catch (error) {
    $("info").textContent = "Fehler: " + error;
  }
  $("toggle").disabled = false;
}

$("toggle").addEventListener("click", toggle);

// ---- Permissions ----
//
// Without the right permissions iOS silently delivers nothing (or only rough
// positions), so problems are shown above the start button with a way to fix them.
// They are checked every few seconds and whenever the app comes back to the
// foreground, e.g. after the user changed them in the Settings app.

/** Problems with the given permissions: [text, isHint]. Empty if all is fine. */
function permissionProblems(p) {
  const problems = [];
  if (p.location === "denied" || p.location === "restricted") {
    problems.push([
      "Kein Standortzugriff: keine Position, keine Geschwindigkeit, keine Aufzeichnung. " +
        "Unter Standort „Immer“ wählen.",
      false,
    ]);
  } else if (p.location === "whenInUse") {
    problems.push([
      "Standort nur „Beim Verwenden der App“. Empfohlen ist „Immer“, damit die " +
        "Aufzeichnung bei gesperrtem Bildschirm sicher weiterläuft.",
      true,
    ]);
  }
  if (p.location !== "denied" && p.location !== "restricted" && !p.preciseLocation) {
    problems.push([
      "„Genauer Standort“ ist aus: Positionen sind nur auf einige Kilometer genau. " +
        "Unter Standort „Genauer Standort“ einschalten.",
      false,
    ]);
  }
  if (p.motion === "denied" || p.motion === "restricted") {
    problems.push([
      "„Bewegung & Fitness“ ist nicht erlaubt: ohne Barometer gibt es kein Vario. " +
        "Unter „Bewegung & Fitness“ einschalten.",
      false,
    ]);
  }
  return problems;
}

async function checkPermissions() {
  let problems = [];
  try {
    lastPermissions = await invoke("permissions");
    problems = permissionProblems(lastPermissions);
  } catch (error) {
    console.warn("permissions", error);
  }
  const list = $("permission-problems");
  list.replaceChildren(
    ...problems.map(([text, isHint]) => {
      const item = document.createElement("li");
      item.textContent = text;
      if (isHint) item.className = "hint";
      return item;
    }),
  );
  showAssist();
}

$("open-settings").addEventListener("click", () => {
  invoke("open_settings").catch((error) => console.warn("open_settings", error));
});
document.addEventListener("visibilitychange", () => {
  if (document.hidden) {
    // A replay in the background stands still and does not jump ahead on return.
    replayView?.pause();
    return;
  }
  checkPermissions();
  syncRound(false);
});

// ---- Interrupted recording ----
//
// If the app ended without "Stop" (killed by iOS, crash, empty battery), the flight is
// saved up to the last few seconds. Say so once, so a cut-off flight is no surprise.

const timeFormat = new Intl.DateTimeFormat("de-DE", { hour: "2-digit", minute: "2-digit" });

async function checkInterrupted() {
  let session = null;
  try {
    session = await invoke("interrupted_session");
  } catch (error) {
    console.warn("interrupted_session", error);
  }
  if (!session) return;
  let text =
    "Die letzte Aufzeichnung wurde unerwartet beendet (z. B. von iOS beendet, " +
    "Absturz oder Akku leer). ";
  const summary = session.flight?.summary;
  if (summary?.startUtc) {
    const start = new Date(summary.startUtc);
    const end = new Date(start.getTime() + summary.durationS * 1000);
    text +=
      `Der Flug vom ${dateFormat.format(start)} ist bis ${timeFormat.format(end)} Uhr ` +
      "gespeichert und steht in der Flugliste.";
  } else if (session.flight) {
    text += `Der Flug ist gespeichert: ${session.flight.fileName}.`;
  } else {
    text += "Es wurde keine Position aufgezeichnet.";
  }
  $("interrupted-text").textContent = text;
  interruptedShown = true;
  showAssist();
}

function hideInterrupted() {
  interruptedShown = false;
  showAssist();
  invoke("dismiss_interrupted_session").catch((error) => console.warn(error));
}

$("dismiss-interrupted").addEventListener("click", hideInterrupted);

// ---- Recorded flights ----

const dateFormat = new Intl.DateTimeFormat("de-DE", {
  weekday: "short",
  day: "2-digit",
  month: "2-digit",
  year: "numeric",
  hour: "2-digit",
  minute: "2-digit",
});

// ---- Lists: tap a row to open it, its actions stand below ----
//
// Flights, regions and airspace files show the same row (`.zg-list-row` of the shared
// components): a title, one line of facts, at most one mark, no buttons. At most one row
// of a list is open; it stays open when the list is drawn again.

const openRows = new Map(); // name of the list -> key of its open row
const rowOpeners = new WeakMap(); // row element -> (open) => void

/**
 * One row of the list `list`. `mark` is a text, an element or null; `progress` shows
 * also while the row is closed; `details` stand above the actions, `footer` below.
 */
function listRow(list, { key, title, facts, mark = null, dimmed = false, className = "",
                         progress = [], details = [], actions = [], footer = [] }) {
  const row = document.createElement("div");
  row.className = ("zg-list-row " + className).trim();
  row.dataset.list = list;
  row.dataset.key = key;
  if (dimmed) row.dataset.dimmed = "";

  const head = document.createElement("button");
  head.type = "button";
  head.className = "zg-list-head";
  const text = document.createElement("span");
  text.className = "zg-list-text";
  const titleElement = document.createElement("span");
  titleElement.className = "zg-list-title";
  titleElement.textContent = title;
  const factsElement = document.createElement("span");
  factsElement.className = "zg-list-facts";
  factsElement.textContent = facts;
  text.append(titleElement, factsElement);
  head.append(text);
  if (mark !== null && mark !== "") {
    let markElement = mark;
    if (typeof mark === "string") {
      markElement = document.createElement("span");
      markElement.textContent = mark;
    }
    markElement.classList.add("zg-list-mark");
    head.append(markElement);
  }
  row.append(head);

  if (progress.length > 0) {
    const box = document.createElement("div");
    box.className = "zg-list-progress";
    box.append(...progress);
    row.append(box);
  }

  const body = document.createElement("div");
  body.className = "zg-list-body";
  const buttons = document.createElement("div");
  buttons.className = "zg-list-actions";
  buttons.append(...actions);
  body.append(...details, buttons, ...footer);
  row.append(body);

  const setOpen = (open) => {
    head.setAttribute("aria-expanded", String(open));
    body.hidden = !open;
    row.toggleAttribute("data-open", open);
  };
  rowOpeners.set(row, setOpen);
  setOpen(openRows.get(list) === key);
  head.addEventListener("click", () => {
    const open = openRows.get(list) !== key;
    if (open) openRows.set(list, key);
    else openRows.delete(list);
    for (const other of document.querySelectorAll(".zg-list-row")) {
      if (other.dataset.list === list) rowOpeners.get(other)?.(other === row && open);
    }
  });
  return row;
}

/** A button that deletes on the second tap within 3 s; `armedChanged` hears both. */
function deleteAction(remove, armedChanged = () => {}) {
  const button = document.createElement("button");
  button.className = "button danger";
  button.textContent = "Löschen";
  let armed = false;
  button.addEventListener("click", async () => {
    if (!armed) {
      armed = true;
      button.textContent = "Wirklich löschen?";
      button.classList.add("on");
      armedChanged(true);
      setTimeout(() => {
        armed = false;
        button.textContent = "Löschen";
        button.classList.remove("on");
        armedChanged(false);
      }, 3000);
      return;
    }
    await remove();
  });
  return button;
}

function flightTitle(flight) {
  const start = flight.summary?.startUtc;
  // The browser converts the UTC time to local time.
  return start ? dateFormat.format(new Date(start)) : flight.fileName;
}

/** Draws the list anew; false if it could not be read (the page says why). */
async function loadFlights() {
  let flights;
  try {
    flights = await invoke("list_flights");
  } catch (error) {
    $("flights-message").textContent = "Fehler: " + error;
    // Also here: after a send the buttons must not stay locked.
    showSendState();
    return false;
  }
  await loadTransfers();
  await loadSyncStates();
  shownFlights = flightsSignature(flights);
  $("flights-message").textContent = flights.length === 0 ? "Noch keine Flüge aufgezeichnet." : "";
  const list = $("flights");
  list.replaceChildren();
  for (const flight of flights) list.append(flightElement(flight));
  showSendState();
  return true;
}

/** What the list shows of the flights: names and marks; it is built anew when this changes. */
function flightsSignature(flights) {
  return JSON.stringify([flights.map((flight) => flight.fileName), [...syncStates.entries()].sort()]);
}

/**
 * Shows the list again if a round brought or took a flight or changed a mark; the open
 * statistics load anew as well.
 */
async function refreshFlightsIfChanged() {
  if (activePage !== "flights" || sending) return;
  let flights;
  try {
    flights = await invoke("list_flights");
    await loadSyncStates();
  } catch (error) {
    console.warn("refresh flights", error);
    return;
  }
  if (flightsSignature(flights) !== shownFlights) {
    loadFlights();
    if (!$("flights-stats").hidden) loadStats();
  }
}

// Built with DOM calls instead of innerHTML: file names are not ours to trust.
function flightElement(flight) {
  const s = flight.summary;
  const active = flight.fileName === recordingFile;
  const facts = s
    ? `${active ? "läuft · " : ""}${duration(s.durationS)} · max. ${s.maxAltitudeM} m · ` +
      `${(s.trackLengthM / 1000).toFixed(1)} km` +
      (flight.takeoffDetected ? "" : " · ohne erkannten Start")
    : "Datei nicht lesbar";

  const show = document.createElement("button");
  show.className = "button primary";
  show.textContent = "Ansehen";
  show.disabled = !s;
  show.addEventListener("click", () => showFlightOnMap(flight));

  // With an account the deletion goes everywhere: the second tap says so.
  const everywhere = document.createElement("p");
  everywhere.className = "hint flight-delete-hint";
  everywhere.hidden = true;
  everywhere.textContent = "Noch einmal tippen: löscht den Flug überall, auch im Flugbuch in Base.";
  // Deleting cannot be undone, so it takes two taps.
  const remove = deleteAction(
    async () => {
      try {
        await invoke("delete_flight", { fileName: flight.fileName });
      } catch (error) {
        $("flights-message").textContent = "Löschen fehlgeschlagen: " + error;
      }
      await loadFlights();
      syncRound(true);
    },
    (armed) => {
      everywhere.hidden = !armed || !syncInfo?.account;
    },
  );
  remove.disabled = active;
  // Not while it may be on its way to Base.
  remove.dataset.whileSending = "locked";
  remove.dataset.active = active ? "yes" : "no";

  // One mark in the row: how the flight stands at Base if Sky is paired, else the mark
  // of the synchronisation. The other one stands inside the opened row.
  const [status, send] = pairedBase ? transferElements(flight.fileName) : [];
  const [sync, why] = syncMark(flight);
  const details = [];
  if (status && sync) {
    const line = document.createElement("div");
    line.className = "flight-states";
    line.append("Abgleich mit dem Server: ", sync);
    details.push(line);
  }
  if (why) details.push(why);
  // "Ansehen" stays the first action (the smoke test presses it).
  const element = listRow("flights", {
    key: flight.fileName,
    title: flightTitle(flight),
    facts,
    mark: status ?? sync ?? null,
    className: "flight",
    details,
    actions: send ? [show, send, remove] : [show, remove],
    footer: [everywhere],
  });
  element.querySelector(".zg-list-facts").classList.add("flight-facts");
  element.dataset.fileName = flight.fileName;
  return element;
}

async function showFlightOnMap(flight) {
  try {
    const points = await invoke("flight_track", { fileName: flight.fileName });
    closeReplay();
    FlightMap.showSavedFlight(points);
    savedFlight = flight;
    showSavedFlightLabel();
    $("saved-flight").style.display = "flex";
    showPage("map");
  } catch (error) {
    $("flights-message").textContent = "Fehler: " + error;
  }
}

$("close-saved-flight").addEventListener("click", () => {
  closeReplay();
  savedFlight = null;
  FlightMap.hideSavedFlight();
  $("saved-flight").style.display = "none";
});

// ---- 3D replay of the saved flight ----
//
// The replay itself (terrain, sky, the flown line, playback, camera) is the shared core in
// `replay/` (copies of `ui-shared/replay/`); here are the button „3D“ and the bar.

const REPLAY_REFUSALS = {
  running: "Während der Aufzeichnung nicht möglich",
  no_points: "Dieser Flug hat keine Höhen",
  no_terrain: "Hier sind keine Höhendaten installiert",
};
const REPLAY_ICONS = {
  play: '<svg viewBox="0 0 24 24" width="22" height="22" aria-hidden="true"><path d="M7 4.5v15l12.5-7.5z" fill="currentColor"/></svg>',
  pause: '<svg viewBox="0 0 24 24" width="22" height="22" aria-hidden="true"><path d="M6.5 4.5h4v15h-4zM13.5 4.5h4v15h-4z" fill="currentColor"/></svg>',
};
/** Keeps the bar above the attribution, which can take two lines. */
const attributionWatch = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(placeReplayBar);

function showSavedFlightLabel() {
  clearTimeout(refusalTimer);
  refusalTimer = null;
  $("saved-flight-label").textContent = savedFlight ? flightTitle(savedFlight) : "";
}

/** Shows why the replay does not open in place of the flight's title, for 4 s. */
function showReplayRefusal(text) {
  clearTimeout(refusalTimer);
  $("saved-flight-label").textContent = text;
  refusalTimer = setTimeout(showSavedFlightLabel, 4000);
}

async function openReplay() {
  if (!savedFlight || replayView) return;
  const request = ++replayRequest;
  const flight = savedFlight;
  if (running) {
    showReplayRefusal(REPLAY_REFUSALS.running);
    return;
  }
  let data = null;
  try {
    replayCore ??= await FlightMap.loadReplay();
    data = await invoke("flight_replay", { fileName: flight.fileName });
  } catch (error) {
    if (request !== replayRequest) return;
    console.warn("flight_replay", error);
    // Unreadable or fewer than two fixes; the core not loading lands here too.
    showReplayRefusal(replayCore ? REPLAY_REFUSALS.no_points : "3D nicht möglich");
    return;
  }
  // Closed, another flight, or the page left meanwhile.
  if (request !== replayRequest || flight !== savedFlight || activePage !== "map") return;
  const refusal = SkyLogic.replayRefusal(data, running);
  const { points, ends } = SkyLogic.replayPoints(data);
  const prepared = refusal ? null : replayCore.prepare(points, ends);
  if (refusal || !prepared) {
    showReplayRefusal(REPLAY_REFUSALS[refusal ?? "no_points"]);
    return;
  }
  showSavedFlightLabel();
  $("replay-time").max = String(prepared.durationMs);
  $("replay-time").value = "0";
  $("saved-flight").style.display = "none";
  $("replay-bar").hidden = false;
  try {
    replayView = FlightMap.openReplay(prepared, (state) => renderReplay(state));
  } catch (error) {
    console.warn("openReplay", error);
    hideReplayBar();
    showReplayRefusal("3D nicht möglich");
    return;
  }
  closeAirspaceInfo();
  renderReplay(replayView.state);
  const attribution = document.querySelector("#map .maplibregl-ctrl-attrib");
  if (attribution && attributionWatch) attributionWatch.observe(attribution);
  placeReplayBar();
}

/** Closes the replay (and stops one being opened); the saved flight's box comes back. */
function closeReplay() {
  replayRequest++;
  if (!replayView) return;
  replayView = null;
  try {
    FlightMap.closeReplay();
  } catch (error) {
    // The map is given back by FlightMap regardless; the vario's Start must not wait on this.
    console.warn("closeReplay", error);
  } finally {
    hideReplayBar();
  }
}

function hideReplayBar() {
  replayDragging = false;
  attributionWatch?.disconnect();
  $("replay-bar").hidden = true;
  if (savedFlight) $("saved-flight").style.display = "flex";
}

function placeReplayBar() {
  const attribution = document.querySelector("#map .maplibregl-ctrl-attrib");
  const page = $("page-map");
  if (!attribution || !page.clientHeight) return;
  const above = page.getBoundingClientRect().bottom - attribution.getBoundingClientRect().top;
  $("replay-bar").style.bottom = `${Math.max(0, Math.round(above)) + 6}px`;
}

/** Shows the state the core reports; only touches what changed. */
function renderReplay(state) {
  const play = $("replay-play");
  const kind = state.playing ? "pause" : "play";
  if (play.dataset.kind !== kind) {
    play.dataset.kind = kind;
    play.innerHTML = REPLAY_ICONS[kind];
    play.setAttribute("aria-label", state.playing ? "Anhalten" : "Abspielen");
  }
  const time = $("replay-time");
  if (!replayDragging) time.value = String(Math.round(state.ms));
  const speed = `${state.speed}×`;
  if ($("replay-speed").textContent !== speed) $("replay-speed").textContent = speed;
  $("replay-follow").setAttribute("aria-selected", String(state.camera === "follow"));
  $("replay-free").setAttribute("aria-selected", String(state.camera === "free"));
  const values = SkyLogic.replayValues(state);
  if ($("replay-values").textContent !== values) $("replay-values").textContent = values;
}

$("replay-open").addEventListener("click", () => {
  openReplay().catch((error) => console.warn("replay", error));
});
$("replay-close").addEventListener("click", () => closeReplay());
$("replay-play").addEventListener("click", () => replayView?.toggle());
$("replay-speed").addEventListener("click", () => {
  if (!replayView || !replayCore) return;
  const { SPEEDS } = replayCore;
  const next = SPEEDS[(SPEEDS.indexOf(replayView.state.speed) + 1) % SPEEDS.length];
  replayView.setSpeed(next);
});
$("replay-follow").addEventListener("click", () => replayView?.setCamera("follow"));
$("replay-free").addEventListener("click", () => replayView?.setCamera("free"));
{
  const time = $("replay-time");
  time.addEventListener("pointerdown", () => (replayDragging = true));
  time.addEventListener("input", () => replayView?.seek(Number(time.value)));
  const letGo = () => {
    if (!replayDragging) return;
    replayDragging = false;
    if (replayView) renderReplay(replayView.state);
  };
  time.addEventListener("change", letGo);
  // Also where the thumb is lifted beside the slider.
  window.addEventListener("pointerup", letGo);
  window.addEventListener("pointercancel", letGo);
}

/**
 * Opens the row of `fileName` in the list and brings it into view. False, with a
 * sentence on the page, if the flight is no longer there.
 */
async function openFlightRow(fileName) {
  // A list that could not be read keeps its own message.
  if (!(await loadFlights())) return false;
  const rows = [...$("flights").querySelectorAll(".zg-list-row")];
  const row = rows.find((element) => element.dataset.key === fileName);
  if (!row) {
    $("flights-message").textContent = "Dieser Flug ist nicht mehr da.";
    return false;
  }
  openRows.set("flights", fileName);
  for (const other of rows) rowOpeners.get(other)?.(other === row);
  row.scrollIntoView({ block: "nearest" });
  return true;
}

// ---- Statistics of the flights ----
//
// A subpage of "Flüge". Rust counts the flight files of the device (stats.rs), SkyLogic
// makes the periods and the texts; this part only draws. Every load has a number and
// only the newest may fill the page.

const statsDay = new Intl.DateTimeFormat("de-DE", { day: "2-digit", month: "2-digit", year: "numeric" });
const statsDate = (ms) => statsDay.format(new Date(ms));

let statsChoice = { kind: "year", year: new Date().getFullYear() };
let statsYear = statsChoice.year; // the year shown last, chosen again by a tap on it
let statsMetric = "seconds"; // or "flights"; switches the chart only
let statsFirstYear = null; // year of the first counted flight, from the last answer
let statsShown = null; // { stats, labels } of the answer on the page
let statsRequest = 0; // answers to older requests are dropped
// The one way to the statistics in Rust. Only the smoke test (smoke.rs) puts another in
// its place, to hold back, fail or empty an answer.
let statsCall = (query) => invoke("flight_statistics", { query });

/** The list (`false`) or the statistics, which start on the current year. */
function showFlightStats(open) {
  // A plain visit of the tab keeps the list where it was; switching views starts on top.
  const switching = $("flights-stats").hidden === open;
  $("flights-home").hidden = open;
  $("flights-stats").hidden = !open;
  if (open) {
    statsYear = new Date().getFullYear();
    statsChoice = { kind: "year", year: statsYear };
    loadStats();
  } else {
    statsRequest++;
  }
  if (switching) $("page-flights").scrollTop = 0;
}

/** The chosen period and metric, the year on its button and whether it can step. */
function showStatsControls() {
  const now = new Date();
  for (const kind of ["weeks", "year", "all"]) {
    $(`stats-period-${kind}`).setAttribute("aria-selected", String(statsChoice.kind === kind));
  }
  $("stats-period-year").textContent = String(statsYear);
  for (const [id, by] of [["stats-year-back", -1], ["stats-year-next", 1]]) {
    $(id).hidden = statsChoice.kind !== "year";
    $(id).disabled = !SkyLogic.statsCanStep(statsChoice, by, now, statsFirstYear);
  }
  for (const metric of ["seconds", "flights"]) {
    $(`stats-metric-${metric}`).setAttribute("aria-selected", String(statsMetric === metric));
  }
}

async function loadStats() {
  const request = ++statsRequest;
  const choice = statsChoice;
  const firstYear = statsFirstYear;
  const now = new Date();
  showStatsControls();
  let stats;
  try {
    stats = await statsCall(SkyLogic.statsQuery(choice, now, firstYear));
  } catch (error) {
    if (request !== statsRequest) return;
    // No old numbers under the message.
    statsShown = null;
    $("stats-body").hidden = true;
    $("stats-empty").hidden = true;
    $("stats-message").textContent = "Statistik konnte nicht geladen werden: " + error;
    $("stats-message").hidden = false;
    return;
  }
  if (request !== statsRequest) return;
  const empty = SkyLogic.statsEmpty(stats);
  statsFirstYear = empty ? null : SkyLogic.statsYearOf(stats.first_flight_ms);
  // "Gesamt" asked from a later first year than there is: once more with its bars.
  if (choice.kind === "all" && statsFirstYear !== null && statsFirstYear < (firstYear ?? now.getFullYear())) {
    loadStats();
    return;
  }
  showStatsControls();
  $("stats-message").hidden = true;
  $("stats-empty").hidden = !empty;
  $("stats-body").hidden = empty;
  statsShown = empty ? null : { stats, labels: SkyLogic.statsBarLabels(choice, now, firstYear) };
  if (empty) return;
  showStatsTiles(SkyLogic.statsTiles(stats, choice));
  showStatsChart();
  showStatsRecords(SkyLogic.statsRecordRows(stats, statsDate));
  showStatsMilestones(SkyLogic.statsMilestoneRows(stats, statsDate));
}

/** Tiles of a label, a number with its unit small behind it, and small lines under it. */
function showStatsTiles(tiles) {
  $("stats-tiles").replaceChildren(
    ...tiles.map(({ id, label, value, unit, notes }) => {
      const tile = document.createElement("div");
      tile.className = "zg-tile stats-tile";
      tile.id = `stats-tile-${id}`;
      const name = document.createElement("span");
      name.className = "zg-tile-label";
      name.textContent = label;
      const big = document.createElement("span");
      big.className = "zg-tile-value";
      big.textContent = value;
      tile.append(name, big);
      if (unit) {
        const small = document.createElement("span");
        small.className = "zg-tile-unit";
        small.textContent = unit;
        tile.append(small);
      }
      for (const note of notes) {
        const line = document.createElement("span");
        line.className = "stats-tile-note";
        line.textContent = note;
        tile.append(line);
      }
      return tile;
    }),
  );
}

const SVG = "http://www.w3.org/2000/svg";
// The geometry of the bar chart, as `renderBars` in Base (apps/base/ui/src/stats-chart.ts).
const CHART_WIDTH = 300;
const CHART_BARS = 90; // height of the bars at their largest
const CHART_LABELS = 16; // room under the bars for their labels
const CHART_GAP = 0.25; // space between two bars, as a share of the room of one bar
const CHART_ALL_LABELS = 12; // up to this many bars each has its label
const CHART_SOME_LABELS = 7; // about as many labels as stand under more bars

/** The bars of the shown answer for the chosen metric; the title of each tells its value. */
function showStatsChart() {
  if (!statsShown) return;
  const { stats, labels } = statsShown;
  const svg = $("stats-chart");
  const heights = SkyLogic.barHeights(stats.bars.map((bar) => SkyLogic.statsBarValue(bar, statsMetric)));
  const count = heights.length;
  svg.setAttribute("viewBox", `0 0 ${CHART_WIDTH} ${CHART_BARS + CHART_LABELS}`);
  const room = count > 0 ? CHART_WIDTH / count : CHART_WIDTH;
  const width = room * (1 - CHART_GAP);
  const step = count <= CHART_ALL_LABELS ? 1 : Math.ceil(count / CHART_SOME_LABELS);
  const shape = (name, attributes) => {
    const element = document.createElementNS(SVG, name);
    for (const [key, value] of Object.entries(attributes)) element.setAttribute(key, String(value));
    return element;
  };
  const parts = [shape("line", { class: "zg-bars-base", x1: 0, x2: CHART_WIDTH, y1: CHART_BARS, y2: CHART_BARS })];
  heights.forEach((height, i) => {
    // The whole column answers to the pointer, so that a low bar shows its value too.
    const column = document.createElementNS(SVG, "g");
    const tip = document.createElementNS(SVG, "title");
    tip.textContent = SkyLogic.statsBarText(labels[i] ?? "", stats.bars[i], statsMetric);
    column.append(tip, shape("rect", {
      class: "zg-bars-hit", x: (i * room).toFixed(2), y: 0, width: room.toFixed(2), height: CHART_BARS,
    }));
    if (height > 0) {
      // A value above zero stays visible, however small it is beside the largest.
      const tall = Math.max(height * CHART_BARS, 1);
      column.append(shape("rect", {
        class: "zg-bars-bar",
        x: (i * room + (room - width) / 2).toFixed(2),
        y: (CHART_BARS - tall).toFixed(2),
        width: width.toFixed(2),
        height: tall.toFixed(2),
        rx: Math.min(2, width / 2),
      }));
    }
    parts.push(column);
    if ((count - 1 - i) % step === 0) {
      const label = shape("text", {
        class: "zg-bars-label", x: (i * room + room / 2).toFixed(2), y: CHART_BARS + CHART_LABELS - 4,
        "text-anchor": "middle",
      });
      label.textContent = labels[i] ?? "";
      parts.push(label);
    }
  });
  svg.replaceChildren(...parts);
}

/** The records, each a button that opens its flight in the list. */
function showStatsRecords(rows) {
  $("stats-records").replaceChildren(
    ...rows.map((row) => {
      const item = document.createElement("li");
      const button = document.createElement("button");
      button.type = "button";
      button.className = "stats-record";
      button.id = `stats-record-${row.kind}`;
      button.setAttribute("aria-label", `${row.title} öffnen`);
      const title = document.createElement("span");
      title.className = "stats-record-label";
      title.textContent = row.title;
      const value = document.createElement("span");
      value.className = "stats-record-value";
      value.textContent = `${row.value} · ${row.name}`;
      button.append(title, value);
      button.addEventListener("click", () => {
        showFlightStats(false);
        openFlightRow(row.fileName);
      });
      item.append(button);
      return item;
    }),
  );
  $("stats-records-block").hidden = rows.length === 0;
}

/** Per ladder the step reached and the next one; ladders with neither are left out. */
function showStatsMilestones(rows) {
  const chip = (text, reached) => {
    const element = document.createElement("span");
    element.className = reached ? "stats-chip reached" : "stats-chip";
    element.textContent = text;
    return element;
  };
  const items = rows.filter((row) => row.reached || row.next).map((row) => {
    const item = document.createElement("li");
    item.id = `stats-ladder-${row.ladder}`;
    if (row.reached) item.append(chip(row.reached, true));
    if (row.next) item.append(chip(row.next, false));
    return item;
  });
  $("stats-milestones").replaceChildren(...items);
  $("stats-milestones-block").hidden = items.length === 0;
}

$("stats-open").addEventListener("click", () => showFlightStats(true));
$("stats-back").addEventListener("click", () => {
  showFlightStats(false);
  loadFlights();
});
for (const kind of ["weeks", "year", "all"]) {
  $(`stats-period-${kind}`).addEventListener("click", () => {
    statsChoice = kind === "year" ? { kind, year: statsYear } : { kind };
    loadStats();
  });
}
for (const [id, by] of [["stats-year-back", -1], ["stats-year-next", 1]]) {
  $(id).addEventListener("click", () => {
    if (!SkyLogic.statsCanStep(statsChoice, by, new Date(), statsFirstYear)) return;
    statsYear += by;
    statsChoice = { kind: "year", year: statsYear };
    loadStats();
  });
}
for (const metric of ["seconds", "flights"]) {
  $(`stats-metric-${metric}`).addEventListener("click", () => {
    statsMetric = metric;
    showStatsControls();
    showStatsChart();
  });
}

// ---- Sending flights to ZeroGrid Base ----
//
// Pairing, the status of each flight and sending run in Rust (send.rs). Sending is only
// possible while the vario is stopped; "Start" or leaving the app pauses a running send,
// and the next send goes on where it stopped. Progress and the end come as the event
// "flight-send".

let pairedBase = null; // { base_id, address, paired_at_ms } or null
let transfers = new Map(); // file name -> { status, sendable, in_batch, … }
let sending = false;

// Texts for the codes Rust gives instead of a message, as in Trail.
const TRANSFER_ERRORS = {
  transfer_unreachable: "Base ist nicht erreichbar. Läuft Base, und ist das Teilen an?",
  transfer_interrupted: "Unterbrochen. Bitte noch einmal versuchen.",
  transfer_busy: "Es wird schon gesendet.",
  transfer_not_paired: "Base kennt dieses Gerät nicht mehr. Bitte neu koppeln.",
  transfer_wrong_base: "An der Adresse antwortet eine andere Base.",
  transfer_base_full: "Auf Base ist nicht genug Platz.",
  transfer_base_outdated: "Bitte Base aktualisieren.",
  transfer_pair_expired: "Der Code ist abgelaufen. Bitte in Base einen neuen zeigen.",
  transfer_pair_used: "Der Code wurde schon benutzt.",
};

const SEND_STATUS = {
  not_sent: "nicht gesendet",
  sent: "gesendet",
  confirm_in_base: "In Base bestätigen",
  deleted_in_base: "In Base gelöscht",
};

const WHILE_RUNNING = "Senden geht nur, wenn Sky gestoppt ist.";
const PAIR_WHILE_RUNNING = "Verbinden geht nur, wenn Sky gestoppt ist und nicht sendet.";

/** The text for an error from Rust: a code gets its text, a sentence stays as it is. */
function transferErrorText(error, failed = "Senden fehlgeschlagen") {
  const code = String(error);
  if (TRANSFER_ERRORS[code]) return TRANSFER_ERRORS[code];
  return /^[a-z0-9_]+$/.test(code) ? `${failed} (${code}).` : code;
}

/** Why a send ended before all flights were sent. */
function stoppedText(code) {
  if (code === "paused") return "Unterbrochen; das nächste Senden macht dort weiter.";
  if (code === "cancelled") return "Abgebrochen.";
  return transferErrorText(code);
}

async function loadPairedBase() {
  try {
    pairedBase = await invoke("paired_base");
  } catch (error) {
    console.warn("paired_base", error);
  }
  showPairing();
}

function showPairing() {
  $("unpair-base").hidden = !pairedBase;
  showConnections();
  showSendState();
}

/** State of Base at home: paired, an address for the maps only, or nothing. */
function baseConnection() {
  if (pairedBase) return { state: "on", text: `● verbunden · ${pairedBase.address}` };
  if (regionList.source) {
    return { state: "partial", text: "◐ nur Karten – zum Senden den QR-Code in Base scannen" };
  }
  return { state: "off", text: "○ nicht verbunden" };
}

/** State of the server: its catalog was read, it did not answer, or there is none. */
function serverConnection() {
  const { serverSource, serverError } = regionList;
  if (serverSource && serverError) return { state: "error", text: "Server nicht erreichbar." };
  if (serverSource && serverRead) return { state: "on", text: `● verbunden · ${serverSource}` };
  return { state: "off", text: "○ nicht verbunden" };
}

/** The two cards of "Verbindungen" and the two rows on top of the settings. */
function showConnections() {
  const base = baseConnection();
  const server = serverConnection();
  for (const [id, shown] of [["base-state", base], ["server-state", server]]) {
    $(id).textContent = shown.text;
    $(id).dataset.state = shown.state;
  }
  $("base-address-open").textContent = regionList.source ? "Adresse ändern" : "Adresse eingeben";
  $("server-address-open").textContent = regionList.serverSource ? "Adresse ändern" : "Adresse eingeben";
  const mark = (shown) => (shown.state === "on" ? "●" : shown.state === "partial" ? "◐" : "○");
  $("settings-connections-value").textContent = `${mark(server)} Server   ${mark(base)} Base`;
  const account = syncInfo?.account;
  $("settings-account-value").textContent =
    account && !claimOpen ? `Angemeldet als ${account.display}` : "Nicht angemeldet";
  showAccountHint();
}

/** Why "Konto" has nothing to sign in to, if so. */
function showAccountHint() {
  let text = "";
  if ($("account").hidden) {
    if (!regionList.serverSource) text = "Zuerst unter Verbindungen den Server eintragen.";
    else if (regionList.serverError) text = "Server nicht erreichbar.";
    else if (accountAsked) text = "Dieser Server hat keine Konten.";
  }
  $("account-none").textContent = text;
  $("account-none").hidden = text === "";
}

async function loadTransfers() {
  try {
    const list = await invoke("flight_transfers");
    transfers = new Map(list.map((transfer) => [transfer.file_name, transfer]));
  } catch (error) {
    console.warn("flight_transfers", error);
    transfers = new Map();
  }
}

/** Status line and button "An Base senden" of one flight in the list, if it has them. */
function transferElements(fileName) {
  const transfer = transfers.get(fileName);
  if (!transfer) return [];
  const status = document.createElement("span");
  status.className = "flight-send-status";
  if (!transfer.sendable) {
    status.textContent = "kann nicht gesendet werden";
    return [status];
  }
  const view = SkyLogic.sendView(transfer, flightSyncState(fileName));
  status.textContent = SEND_STATUS[transfer.status] ?? transfer.status;
  const send = document.createElement("button");
  send.className = "button";
  send.textContent = view.title;
  send.dataset.whileSending = "locked";
  send.dataset.whileRunning = "locked";
  send.addEventListener("click", () => sendFlights([fileName], false));
  return [view.showStatus ? status : undefined, send];
}

/** The mark of the synchronisation of a flight; undefined without an account. */
function flightSyncState(fileName) {
  return syncInfo?.account ? syncStates.get(fileName) : undefined;
}

/** The flights "Neue an Base senden" sends: not those the account synchronises. */
function sendBatch() {
  return [...transfers.values()].filter(
    (transfer) => SkyLogic.sendView(transfer, flightSyncState(transfer.file_name)).inBatch,
  );
}

/** Enables and labels the buttons for the current pairing, flight list and send. */
function showSendState() {
  const batch = sendBatch().length;
  // With Base: the button. With an account: how the synchronisation stands. With
  // neither: where to set one up. With both the button shows only while a flight
  // waits that the account does not synchronise.
  const account = Boolean(syncInfo?.account) && !claimOpen;
  const sendNew = $("send-new");
  sendNew.hidden = pairedBase === null || (account && batch === 0);
  sendNew.textContent = `Neue an Base senden (${batch})`;
  sendNew.disabled = running || sending || batch === 0;
  $("flights-sync").hidden = !account;
  $("flights-sync").textContent = account ? "Server: " + syncStatusText(syncInfo) : "";
  $("flights-setup").hidden = pairedBase !== null || account;
  $("cancel-send").hidden = !sending;
  // Not during a flight either: pairing waits until Sky is stopped, like sending.
  $("pair-base").disabled = sending || running || pairing;
  $("unpair-base").disabled = sending || running;
  for (const button of document.querySelectorAll("#flights [data-while-sending]")) {
    button.disabled =
      sending || (button.dataset.whileRunning !== undefined && running) || button.dataset.active === "yes";
  }
  if (running) {
    $("send-message").textContent = WHILE_RUNNING;
  } else if ($("send-message").textContent === WHILE_RUNNING) {
    $("send-message").textContent = "";
  }
}

async function sendFlights(fileNames, batch) {
  if (running || sending || fileNames.length === 0) return;
  $("send-message").textContent = "";
  // Before asking Rust: the end of the send may come before its answer.
  sending = true;
  $("send-progress-text").textContent = "Wird mit Base abgeglichen …";
  $("send-bar").removeAttribute("value");
  $("send-progress").hidden = false;
  showSendState();
  try {
    await invoke("send_flights", { fileNames, batch });
  } catch (error) {
    sending = false;
    $("send-progress").hidden = true;
    showSendState();
    $("send-message").textContent = transferErrorText(error);
  }
}

const kilobytes = (bytes) => `${Math.ceil(bytes / 1000)} kB`;

const SEND_PHASE = {
  comparing: () => "Wird mit Base abgeglichen …",
  uploading: (p) => `Wird gesendet … ${kilobytes(p.done_bytes)} von ${kilobytes(p.total_bytes)}`,
  importing: () => "Base übernimmt den Flug …",
};

function showSendProgress(progress) {
  const phase = (SEND_PHASE[progress.phase] ?? (() => "Wird gesendet …"))(progress);
  $("send-progress-text").textContent =
    progress.total > 1 ? `Flug ${progress.index + 1} von ${progress.total}: ${phase}` : phase;
  const bar = $("send-bar");
  if (progress.phase === "uploading" && progress.total_bytes > 0) {
    bar.value = Math.min(progress.done_bytes / progress.total_bytes, 1);
  } else {
    bar.removeAttribute("value");
  }
}

/** "3 gesendet, 1 in Base gelöscht, 1 Fehler", then why it stopped early, if it did. */
function summaryText(summary) {
  const failed = summary.flights.filter((flight) => flight.error);
  const sent = summary.flights.filter(
    (flight) => !flight.error && (flight.status === "sent" || flight.status === "confirm_in_base"),
  ).length;
  const deleted = summary.flights.filter(
    (flight) => !flight.error && flight.status === "deleted_in_base",
  ).length;
  let text =
    `${sent} gesendet` +
    (deleted > 0 ? `, ${deleted} in Base gelöscht` : "") +
    (failed.length > 0 ? `, ${failed.length} Fehler` : "");
  if (summary.stopped) {
    text += ". " + stoppedText(summary.stopped);
  } else if (failed.length > 0) {
    text += ". " + transferErrorText(failed[0].error);
  }
  return text;
}

window.__TAURI__.event.listen("flight-send", async ({ payload }) => {
  if (!payload.summary) {
    // Also after the page was reloaded during a send.
    if (!sending) {
      sending = true;
      $("send-progress").hidden = false;
      showSendState();
    }
    showSendProgress(payload);
    return;
  }
  sending = false;
  $("send-progress").hidden = true;
  if (activePage === "flights") {
    await loadFlights();
  } else {
    await loadTransfers();
    showSendState();
  }
  $("send-message").textContent = summaryText(payload.summary);
});

$("flights-open-connections").addEventListener("click", () => {
  showPage("settings");
  showSettings("connections");
});

$("send-new").addEventListener("click", () => {
  const batch = sendBatch();
  sendFlights(
    batch.map((transfer) => transfer.file_name),
    true,
  );
});

$("cancel-send").addEventListener("click", () => {
  invoke("cancel_send").catch((error) => console.warn("cancel_send", error));
});

/** How often to ask Base while the flight page is open and a flight waits there. */
const WAITING_POLL_MS = 5000;
let refreshing = false;

/** Asks Base about flights waiting there; the list is shown again if any changed. */
async function refreshTransfers() {
  if (!pairedBase || running || sending || refreshing) return;
  refreshing = true;
  try {
    if ((await invoke("refresh_flight_transfers")) && activePage === "flights" && !sending) {
      loadFlights();
    }
  } catch (error) {
    // Base is often not running; the list shows what Sky knows.
    console.warn("refresh_flight_transfers", error);
  } finally {
    refreshing = false;
  }
}

// "In Base bestätigen" turns into "gesendet" on its own once the flight was taken in
// Base, without opening the page again.
setInterval(() => {
  if (activePage !== "flights" || document.hidden) return;
  const waiting = [...transfers.values()].some((transfer) => transfer.status === "confirm_in_base");
  if (waiting) refreshTransfers();
}, WAITING_POLL_MS);

let pairing = false; // the scanner is open or a pairing is on its way

/** Where a message about a scanned code belongs: the open subpage. */
function scanSay(text) {
  if (!$("sub-account").hidden) accountSay(text);
  else $("pairing-message").textContent = text;
}

/** Scans one code of ZeroGrid, whatever kind, and passes it on. */
async function scanAnyCode() {
  if (pairing) return;
  pairing = true;
  showSendState();
  scanSay("");
  try {
    // The desktop smoke test has no camera and hands over its code instead (smoke.rs).
    const injected = window.smokePairCode;
    delete window.smokePairCode;
    const scan = injected ? { kind: "pair", code: injected, message: null } : await invoke("scan_code");
    await handleScanned(scan);
  } catch (error) {
    scanSay("Scannen fehlgeschlagen: " + error);
  } finally {
    pairing = false;
    showSendState();
  }
}

/**
 * Passes a scanned code on by its kind: "pair" pairs with Base, "map" sets the address
 * of Base for the maps, "account" belongs to the subpage "Konto". Without a kind there
 * is at most a sentence to show.
 */
async function handleScanned(scan) {
  if (!scan.kind || !scan.code) {
    if (scan.message) scanSay(scan.message);
    return;
  }
  if (scan.kind === "account") {
    if (activePage !== "settings") showPage("settings");
    showSettings("account");
    useAccountCode(scan.code);
    return;
  }
  if (activePage !== "settings") showPage("settings");
  showSettings("connections");
  if (scan.kind === "map") {
    $("set-map-source").value = scan.code;
    await connectMapSource();
    return;
  }
  // Like sending: not during a flight. The scanner of "Konto" is open then.
  if (running || sending) {
    $("pairing-message").textContent = PAIR_WHILE_RUNNING;
    return;
  }
  try {
    $("pairing-message").textContent = "Verbinde mit Base …";
    pairedBase = await invoke("pair_base", { code: scan.code });
    $("pairing-message").textContent = "";
    // One code for both: the maps come from this Base now.
    const source = await invoke("get_map_source");
    $("set-map-source").value = source;
    regionList.source = source;
    catalogShown = false;
    showPairing();
    refreshRegions();
    if (activePage === "flights") loadFlights();
  } catch (error) {
    $("pairing-message").textContent = transferErrorText(error, "Verbinden fehlgeschlagen");
  }
}

$("pair-base").addEventListener("click", scanAnyCode);

for (const [button, block, field] of [
  ["base-address-open", "base-address", "set-map-source"],
  ["server-address-open", "server-address", "set-map-server"],
]) {
  $(button).addEventListener("click", () => {
    $(block).hidden = !$(block).hidden;
    if (!$(block).hidden) $(field).focus();
  });
}

for (const name of SETTINGS_PAGES) {
  $("settings-" + name).addEventListener("click", () => showSettings(name));
}
for (const back of document.querySelectorAll("#page-settings .zg-back")) {
  back.addEventListener("click", () => showSettings(null));
}

// A second tap within 3 s confirms: `confirm()` shows nothing in the iOS web view and
// always answers "cancel".
let unpairArmed = null;
$("unpair-base").addEventListener("click", async () => {
  const button = $("unpair-base");
  if (!unpairArmed) {
    button.textContent = "Wirklich aufheben?";
    button.classList.add("on");
    $("pairing-message").textContent =
      "Danach sendet Sky erst nach einem neuen Scan wieder Flüge. Die Karten bleiben.";
    unpairArmed = setTimeout(disarmUnpair, 3000);
    return;
  }
  disarmUnpair();
  try {
    await invoke("unpair_base");
  } catch (error) {
    $("pairing-message").textContent = transferErrorText(error, "Aufheben fehlgeschlagen");
  }
  await loadPairedBase();
  await loadTransfers();
  showSendState();
});

function disarmUnpair() {
  clearTimeout(unpairArmed);
  unpairArmed = null;
  $("unpair-base").textContent = "Verbindung aufheben";
  $("unpair-base").classList.remove("on");
  $("pairing-message").textContent = "";
}

// ---- Account and synchronisation with the ZeroGrid Server ----
//
// Signing in, the rounds and the state of each flight run in Rust (sync.rs, sky-sync).
// The page decides when a round runs: when the app opens or comes back, after "Stop",
// after deleting a flight, and regularly while it is visible and stopped; Rust decides
// whether an unforced round is due (every 60 s, longer after failures). Passwords and
// codes are taken out of their fields for the call only and never logged.

let syncInfo = null; // SyncInfo from Rust: { account, running, last_sync_at_ms, problem, waiting, problems }
let accountAvailable = false; // the server under "Verbindungen" has accounts
let accountAsked = false; // the server was asked whether it has accounts
let accountRequest = 0; // answers to older requests are dropped
let accountWorking = false; // a sign-in or sign-out is under way
let claimOpen = false; // signed in, the question about the flights is not answered yet
// Set while that question may be open, also across a restart: an app that ended before
// "Ja" or "Nein" signs out at its next start, before any round.
const CLAIM_OPEN_KEY = "sky.accountClaimOpen";
let syncCalling = false; // a forced round was asked for and has not answered
let syncStates = new Map(); // file name -> "synced" | "waiting" | "not_synced" | "problem"
let shownFlights = ""; // flightsSignature of the list shown

/** How often the page asks for an unforced round; Rust runs one only every 60 s. */
const SYNC_TICK_MS = 10000;

const SYNC_MARK = {
  synced: "✓ abgeglichen",
  waiting: "↑ wartet",
  not_synced: "– nicht abgeglichen",
  problem: "! Problem",
};

// Texts for the codes of the account commands, as in Base and Trail.
const ACCOUNT_ERRORS = {
  wrong_credentials: "Passwort falsch",
  signed_out: "Dieses Gerät wurde am Server abgemeldet. Bitte neu anmelden.",
  disabled: "Dieses Konto ist gesperrt.",
  expired_code: "Der Code ist abgelaufen oder schon benutzt.",
  invalid_code: "Den Code gibt es nicht.",
  weak_password: "Das Passwort braucht mindestens 8 Zeichen.",
  not_a_server: "Unter dieser Adresse antwortet kein ZeroGrid-Server",
  accounts_off: "Dieser Server hat keine Konten eingerichtet.",
  unreachable: "Server nicht erreichbar",
  bad_address: "Bitte zuerst die Adresse des Servers eintragen.",
  not_signed_in: "Niemand ist angemeldet.",
  while_running: "Abgleich nur, wenn Sky gestoppt ist",
  unsupported: "Der Server ist zu alt für den Abgleich. Bitte den Server aktualisieren.",
  no_sync: "Der Server ist zu alt für den Abgleich. Bitte den Server aktualisieren.",
  server_error: "Der Server hat die Anfrage nicht angenommen.",
  not_found: "Der Server hat die Anfrage nicht angenommen.",
  storage: "Eine Datei auf diesem Gerät ließ sich nicht lesen oder schreiben.",
};

function accountErrorText(error) {
  const code = error?.code ?? String(error);
  if (code === "too_many_attempts") {
    return `Zu viele Versuche. Bitte in ${error.retryAfterS ?? 30} Sekunden noch einmal.`;
  }
  return ACCOUNT_ERRORS[code] ?? `Unerwarteter Fehler (${code})`;
}

/** "gerade eben", "vor 2 Minuten", "gestern" … as in Base. */
function agoText(ms) {
  const minutes = Math.floor((Date.now() - ms) / 60000);
  if (minutes < 1) return "gerade eben";
  if (minutes < 60) return minutes === 1 ? "vor 1 Minute" : `vor ${minutes} Minuten`;
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return hours === 1 ? "vor 1 Stunde" : `vor ${hours} Stunden`;
  const days = Math.floor(hours / 24);
  return days === 1 ? "gestern" : `vor ${days} Tagen`;
}

const SYNC_PROBLEMS = {
  unreachable: "Server nicht erreichbar",
  clock: "Bitte Datum und Uhrzeit des Geräts prüfen",
  signed_out: "Dieses Gerät wurde abgemeldet",
  storage: "Abgleich fehlgeschlagen",
};

function syncStatusText(info) {
  if (info.running || syncCalling) return "Abgleich läuft …";
  if (info.problem) return SYNC_PROBLEMS[info.problem] ?? "Abgleich fehlgeschlagen";
  if (info.last_sync_at_ms) return "✓ abgeglichen " + agoText(info.last_sync_at_ms);
  return "Noch nicht abgeglichen";
}

/** "2 Flüge warten noch", and entries with a problem. */
function syncBacklogText(info) {
  const parts = [];
  if (info.waiting > 0) {
    parts.push(info.waiting === 1 ? "1 Flug wartet noch" : `${info.waiting} Flüge warten noch`);
  }
  if (info.problems > 0) {
    parts.push(
      (info.problems === 1 ? "1 Eintrag" : `${info.problems} Einträge`) +
        " mit Problem – „Jetzt abgleichen“ versucht es erneut",
    );
  }
  return parts.join(" · ");
}

function accountSay(text) {
  $("account-message").textContent = text;
}

/** Reads the state and whether the server has accounts, then shows the section. */
async function loadAccount() {
  const request = ++accountRequest;
  try {
    let info = await invoke("account_info");
    if (!claimOpen && localStorage.getItem(CLAIM_OPEN_KEY)) {
      // The question about the flights was never answered: no "Ja", no round.
      if (info.account) info = await invoke("account_sign_out");
      localStorage.removeItem(CLAIM_OPEN_KEY);
    }
    if (request !== accountRequest) return;
    setSyncInfo(info);
  } catch (error) {
    console.warn("account_info", error);
  }
  showAccount();
  if (syncInfo?.account) return;
  // Without an account: only if the server has accounts. Asking may take a while.
  let available = false;
  try {
    available = await invoke("account_available");
  } catch (error) {
    console.warn("account_available", error);
  }
  if (request !== accountRequest) return;
  accountAvailable = available;
  accountAsked = true;
  showAccount();
}

/** Takes a new state; the flight list follows if the account came or went. */
function setSyncInfo(info) {
  const had = Boolean(syncInfo?.account);
  syncInfo = info;
  if (had !== Boolean(info?.account) && activePage === "flights") loadFlights();
}

function showAccount() {
  const info = syncInfo;
  const account = info?.account ?? null;
  const asking = !$("account-question").hidden;
  // A scanned invitation waits in its field for the new password.
  const codeWaiting = $("account-code").value.trim() !== "";
  $("account").hidden = !(account || accountAvailable || asking || codeWaiting);
  showConnections();
  showSendState();
  const signedIn = Boolean(account) && !claimOpen;
  // Signed out by the server: the account stays shown, signing in again is offered.
  $("account-signed-out").hidden = asking || (signedIn && info.problem !== "signed_out");
  $("account-signed-in").hidden = asking || !signedIn;
  $("account-scan").hidden = !scannerAvailable;
  for (const id of ["account-sign-in", "account-redeem", "account-scan", "account-sign-out"]) {
    $(id).disabled = accountWorking;
  }
  if (!signedIn) return;
  $("account-name").textContent = `${account.display} (${account.login})`;
  $("account-status").textContent = syncStatusText(info);
  $("account-waiting").textContent = syncBacklogText(info);
}

// A question on the page: `confirm()` shows nothing in the iOS web view.
let questionAnswer = null;

function askOnPage(text, detail, yes, no) {
  questionAnswer?.(false);
  $("account-question-text").textContent = text;
  $("account-question-detail").textContent = detail;
  $("account-question-detail").hidden = !detail;
  $("account-question-yes").textContent = yes;
  $("account-question-no").textContent = no;
  $("account-question").hidden = false;
  showAccount();
  return new Promise((resolve) => {
    questionAnswer = resolve;
  });
}

function answerQuestion(yes) {
  const resolve = questionAnswer;
  questionAnswer = null;
  $("account-question").hidden = true;
  showAccount();
  resolve?.(yes);
}

$("account-question-yes").addEventListener("click", () => answerQuestion(true));
$("account-question-no").addEventListener("click", () => answerQuestion(false));

/** "Die 12 Flüge auf diesem Gerät gehören künftig zum Konto ‚Alex‘ …" */
function claimText(count, name) {
  return count === 1
    ? `Der eine Flug auf diesem Gerät gehört künftig zum Konto ‚${name}‘ und wird mit dem Server abgeglichen.`
    : `Die ${count} Flüge auf diesem Gerät gehören künftig zum Konto ‚${name}‘ und werden mit dem Server abgeglichen.`;
}

/**
 * Signs in with `command` and `args`. With flights on the device the question about
 * them comes after the server said yes (only then the name is known); "Nein" signs the
 * new device out again. A code for another server asks first whether to use it.
 * `invalidHint`: added to "Den Code gibt es nicht.".
 */
async function signIn(command, args, fields, invalidHint = "") {
  if (accountWorking) return;
  accountWorking = true;
  accountSay("Einen Moment …");
  showAccount();
  let signedIn = false;
  try {
    const count = await invoke("account_claim_count");
    // No round until the question is answered.
    claimOpen = true;
    if (count > 0) localStorage.setItem(CLAIM_OPEN_KEY, "1");
    let info;
    try {
      info = await invoke(command, args);
    } catch (error) {
      claimOpen = false;
      localStorage.removeItem(CLAIM_OPEN_KEY);
      if (error?.code !== "other_server") throw error;
      accountSay("");
      const use = await askOnPage(
        `Server ${error.server} verwenden?`,
        "Die Adresse wird unter „Verbindungen“ eingetragen.",
        "Verwenden",
        "Abbrechen",
      );
      if (!use) return;
      if (!(await useServer(error.server))) return;
      accountWorking = false;
      return await signIn(command, args, fields, invalidHint);
    }
    for (const id of fields) $(id).value = "";
    setSyncInfo(info);
    accountSay("");
    if (count > 0) {
      const yes = await askOnPage(claimText(count, info.account.display), "", "Ja", "Nein");
      if (!yes) {
        setSyncInfo(await invoke("account_sign_out"));
        localStorage.removeItem(CLAIM_OPEN_KEY);
        return;
      }
    }
    // Answered with "Ja", or there was no question.
    localStorage.removeItem(CLAIM_OPEN_KEY);
    signedIn = true;
  } catch (error) {
    const hint = error?.code === "invalid_code" && invalidHint ? " " + invalidHint : "";
    accountSay(accountErrorText(error) + hint);
  } finally {
    claimOpen = false;
    accountWorking = false;
    showAccount();
  }
  if (signedIn) {
    if (activePage === "flights") loadFlights();
    syncRound(true);
  }
}

/** Stores the address of a scanned code as the server under "Verbindungen". */
async function useServer(server) {
  try {
    $("set-map-server").value = await invoke("set_map_server", { source: server });
    regionList.serverSource = $("set-map-server").value;
    regionList.serverError = null;
    catalogShown = false;
    serverRead = false;
    accountAsked = false;
    refreshRegions();
    return true;
  } catch (error) {
    accountSay("Server nicht übernommen: " + error);
    return false;
  }
}

$("account-sign-in").addEventListener("click", () => {
  signIn(
    "account_sign_in",
    { login: $("account-login").value.trim(), password: $("account-password").value },
    ["account-password"],
  );
});

// An invitation with a new password; a code of "Gerät hinzufügen" without one.
$("account-redeem").addEventListener("click", () => {
  const code = $("account-code").value.trim();
  const password = $("account-new-password").value;
  if (!code) return;
  if (password) {
    signIn("account_redeem_invite", { code, password }, ["account-code", "account-new-password"]);
  } else {
    // An invitation typed without a new password is sent as such a code.
    signIn("account_use_code", { code, password: null }, ["account-code"],
      "Für eine Einladung bitte auch ein neues Passwort eingeben.");
  }
});

/** A scanned code for an account: an invitation waits for a password, a login signs in. */
function useAccountCode(code) {
  if (code.trim().startsWith("zerogrid://invite?")) {
    $("account-code").value = code.trim();
    showAccount();
    $("account-new-password").focus();
    accountSay("Bitte ein neues Passwort eingeben und „Einlösen“ tippen.");
  } else {
    signIn("account_use_code", { code, password: null }, []);
  }
}

$("account-scan").addEventListener("click", scanAnyCode);

// A second tap within 3 s confirms, as with "Verbindung aufheben".
let signOutArmed = null;
$("account-sign-out").addEventListener("click", async () => {
  const button = $("account-sign-out");
  if (!signOutArmed) {
    button.textContent = "Wirklich abmelden?";
    button.classList.add("on");
    accountSay("Noch einmal tippen: abmelden. Die Flüge bleiben auf diesem Gerät.");
    signOutArmed = setTimeout(disarmSignOut, 3000);
    return;
  }
  disarmSignOut();
  accountWorking = true;
  showAccount();
  try {
    setSyncInfo(await invoke("account_sign_out"));
  } catch (error) {
    accountSay(accountErrorText(error));
  } finally {
    accountWorking = false;
  }
  loadAccount();
});

function disarmSignOut() {
  clearTimeout(signOutArmed);
  signOutArmed = null;
  $("account-sign-out").textContent = "Abmelden";
  $("account-sign-out").classList.remove("on");
  accountSay("");
}

$("account-sync-now").addEventListener("click", () => {
  if (running) {
    accountSay(ACCOUNT_ERRORS.while_running);
    return;
  }
  syncRound(true);
});

/**
 * Asks Rust for a round. Unforced ones run only when due; none runs while Sky is
 * flying or the question about the flights is open.
 */
async function syncRound(forced) {
  if (!syncInfo?.account || claimOpen || running) return;
  if (forced) {
    syncCalling = true;
    accountSay("");
    showAccount();
  }
  try {
    setSyncInfo(await invoke("account_sync", { forced }));
  } catch (error) {
    if (forced) accountSay(accountErrorText(error));
  } finally {
    if (forced) syncCalling = false;
    showAccount();
  }
}

// The end of every round, also of one the page did not ask for.
window.__TAURI__.event.listen("account-sync", ({ payload }) => {
  setSyncInfo(payload);
  showAccount();
  refreshFlightsIfChanged();
});

async function loadSyncStates() {
  if (!syncInfo?.account) {
    syncStates = new Map();
    return;
  }
  try {
    syncStates = new Map(Object.entries(await invoke("flight_sync_states")));
  } catch (error) {
    console.warn("flight_sync_states", error);
    syncStates = new Map();
  }
}

/** The mark of a flight in the list, and the explanation of "nicht abgeglichen". */
function syncMark(flight) {
  const state = flightSyncState(flight.fileName);
  if (!state) return [];
  const mark = document.createElement("span");
  mark.className = "flight-sync";
  mark.dataset.state = state;
  mark.textContent = SYNC_MARK[state] ?? state;
  if (state === "problem") mark.title = "Abgleich fehlgeschlagen – siehe Konto";
  if (state !== "not_synced") return [mark];
  // Why: shown in the opened row.
  const why = document.createElement("p");
  why.className = "hint flight-sync-why";
  // Too large for the server counts as not readable as well.
  why.textContent =
    flight.summary && !flight.takeoffDetected
      ? "Kein Start erkannt – lässt sich einzeln an Base senden"
      : "Datei nicht lesbar";
  return [mark, why];
}

// ---- Settings ----

// [input id, output id, field of the settings object, how to show the value]
const settingInputs = [
  ["set-climb", "out-climb", "climbThresholdMps", (v) => signed(v) + " m/s"],
  ["set-sink", "out-sink", "sinkThresholdMps", (v) => signed(v) + " m/s"],
  ["set-volume", "out-volume", "volume", (v) => Math.round(v * 100) + " %"],
  ["set-damping", "out-damping", "dampingS", (v) => v.toFixed(1) + " s"],
  ["set-takeoff-speed", "out-takeoff-speed", "takeoffSpeedKmh", (v) => Math.round(v) + " km/h"],
];

function showSettingValues() {
  for (const [input, output, field, format] of settingInputs) {
    $(input).value = settings[field];
    $(output).textContent = format(settings[field]);
  }
  $("set-glide-window").value = String(settings.glideWindowS);
  const toneAfterTakeoff = $("set-tone-after-takeoff");
  toneAfterTakeoff.classList.toggle("on", settings.toneAfterTakeoff);
  toneAfterTakeoff.textContent = settings.toneAfterTakeoff
    ? "Ton erst ab Start: an"
    : "Ton erst ab Start: aus";
  $("set-circle-hold").value = String(settings.circleViewHoldS);
  $("set-thermal-return").value = String(settings.thermalReturnMin);
  const assistant = $("set-assistant");
  assistant.classList.toggle("on", settings.assistantEnabled);
  assistant.textContent = settings.assistantEnabled ? "Thermikassistent: an" : "Thermikassistent: aus";
  const hotspots = $("set-hotspots");
  hotspots.classList.toggle("on", settings.hotspotsEnabled);
  hotspots.textContent = settings.hotspotsEnabled ? "Thermikpunkte: an" : "Thermikpunkte: aus";
  $("set-hotspot-reserve").value = String(settings.hotspotReserveM);
  showRowValues();
}

// The values of "Start und Landung"; their messages stand on that page.
const TAKEOFF_FIELDS = ["toneAfterTakeoff", "takeoffSpeedKmh", "glideWindowS"];

async function applySettings(changed, message = "settings-message") {
  try {
    await invoke("set_settings", { settings: changed });
    const hotspotsWereOn = hotspotsOn();
    settings = changed;
    $(message).textContent = "";
    hotspotSettingsApplied(hotspotsWereOn);
  } catch (error) {
    // Rust rejected the values (or could not save them): show why.
    $(message).textContent = "Nicht übernommen: " + error;
  }
  showSettingValues();
}

for (const [input, output, field, format] of settingInputs) {
  // "input" fires while dragging: only update the number. "change" fires on release:
  // apply and save.
  $(input).addEventListener("input", () => {
    $(output).textContent = format(Number($(input).value));
  });
  $(input).addEventListener("change", () => {
    const message = TAKEOFF_FIELDS.includes(field) ? "takeoff-message" : "settings-message";
    applySettings({ ...settings, [field]: Number($(input).value) }, message);
  });
}

$("set-glide-window").addEventListener("change", () => {
  applySettings({ ...settings, glideWindowS: Number($("set-glide-window").value) }, "takeoff-message");
});

$("set-tone-after-takeoff").addEventListener("click", () => {
  applySettings({ ...settings, toneAfterTakeoff: !settings.toneAfterTakeoff }, "takeoff-message");
});

// The values of "Thermikassistent"; their messages stand on that page.
$("set-assistant").addEventListener("click", () => {
  applySettings({ ...settings, assistantEnabled: !settings.assistantEnabled }, "assistant-message");
});
$("set-circle-hold").addEventListener("change", () => {
  applySettings({ ...settings, circleViewHoldS: Number($("set-circle-hold").value) }, "assistant-message");
});
$("set-thermal-return").addEventListener("change", () => {
  applySettings({ ...settings, thermalReturnMin: Number($("set-thermal-return").value) }, "assistant-message");
});
$("set-hotspots").addEventListener("click", () => {
  applySettings({ ...settings, hotspotsEnabled: !settings.hotspotsEnabled }, "assistant-message");
});
$("set-hotspot-reserve").addEventListener("change", () => {
  applySettings({ ...settings, hotspotReserveM: Number($("set-hotspot-reserve").value) }, "assistant-message");
});

// "Standardwerte" stands on several pages and resets the values of its own page only.
$("reset-settings").addEventListener("click", async () => {
  applySettings(SkyLogic.resetPage("vario", settings, await invoke("default_settings")));
});
$("reset-takeoff").addEventListener("click", async () => {
  applySettings(SkyLogic.resetPage("takeoff", settings, await invoke("default_settings")), "takeoff-message");
});
$("reset-assistant").addEventListener("click", async () => {
  applySettings(
    SkyLogic.resetPage("assistant", settings, await invoke("default_settings")),
    "assistant-message",
  );
});

function showTestTone() {
  $("tone-climb").classList.toggle("on", testTone === 2.5);
  $("tone-sink").classList.toggle("on", testTone === -4);
}

async function toggleTone(climb) {
  testTone = testTone === climb ? null : climb;
  await invoke("test_tone", { climbRateMps: testTone });
  showTestTone();
}

function showTestAlert() {
  $("alert-near").classList.toggle("on", testAlert === "near");
  $("alert-alarm").classList.toggle("on", testAlert === "alarm");
}

async function toggleAlert(level) {
  testAlert = testAlert === level ? null : level;
  try {
    await invoke("test_alert", { level: testAlert });
  } catch (error) {
    console.warn("test_alert", error);
  }
  showTestAlert();
}

$("alert-near").addEventListener("click", () => toggleAlert("near"));
$("alert-alarm").addEventListener("click", () => toggleAlert("alarm"));
$("tone-climb").addEventListener("click", () => toggleTone(2.5));
$("tone-sink").addEventListener("click", () => toggleTone(-4));

// ---- Map ----

let lastFix = null; // { latitude, longitude } of the last GPS fix

FlightMap.configure({
  onFollowChange: (follow) => $("follow").classList.toggle("on", follow),
  onMessage: (text) => {
    $("map-message").textContent = text;
    $("map-message").style.display = text ? "block" : "none";
  },
  onTap: showAirspacesAt,
  onMoveEnd: hotspotsAfterMove,
  formatDistance: distance,
});
$("follow").addEventListener("click", () => FlightMap.toggleFollow());

// ---- Thermal map ----

let thermalSettings = {
  enabled: false, season: "auto", dayTime: "auto", opacityLight: 60, opacityDark: 35,
};

async function saveThermalSettings() {
  try {
    await invoke("set_thermal_map", { settings: thermalSettings });
  } catch (error) {
    console.warn("set_thermal_map", error);
  }
  showThermalSettings();
  refreshThermal();
  // The kk7 points show with the "Thermik" button, and a view may need a request now.
  showHotspots();
  refreshHotspotsInView();
}

// ---- Thermal points of kk7 ----
//
// Rust stores the points and chooses the one in reach (hotspot_store.rs, the engine); the
// page ticks with every fix (the stored points reach the engine, a request may follow on
// the ground) and draws them. Requests to kk7 are only ever made by
// Rust, which checks the settings and the ground again. Errors of these calls (no valid
// position or view, no data folder) are dropped: nothing about them is ever shown.

// The settings "Thermikpunkte" and "Thermikassistent" are both on: without the assistant
// there are no thermal points.
const hotspotsOn = () => Boolean(settings?.hotspotsEnabled && settings?.assistantEnabled);
// What the map waits after it stopped moving before it asks for the points in view (ms),
// and how long it lets itself be put off by a map that keeps moving (following the own
// position moves it with every status).
const HOTSPOT_VIEW_DEBOUNCE_MS = 500;
const HOTSPOT_VIEW_MAX_WAIT_MS = 2000;

let hotspotTickAt = null; // when hotspots_tick was called last (ms), null: not since there is a fix
let hotspotPlace = null; // { latitude, longitude } of the last status's fix, else null
let hotspotLayer = null; // the layer of the flight (`status.thermal.hotspotLayer`), null on the ground
let hotspotChosen = null; // the point in the assist row (`status.thermal.next`) or null
let viewHotspots = []; // the answer of the last hotspots_in_view
let hotspotViewRequest = 0; // a slow answer cannot overwrite a newer one
let hotspotViewTimer = null;
let hotspotViewWaitSince = null;

/** The points of the status: the tick with a fix and the chosen point on the map. */
function renderHotspots(status) {
  hotspotPlace = SkyLogic.hotspotTickPlace(status);
  hotspotLayer = status?.thermal?.hotspotLayer ?? null;
  hotspotChosen = status?.thermal?.next ?? null;
  tickHotspots();
  showHotspots();
}

/** Calls hotspots_tick at once with a fix, then every 10 s (SkyLogic.hotspotTickStep). */
function tickHotspots() {
  if (!hotspotsOn()) {
    hotspotTickAt = null;
    return;
  }
  const step = SkyLogic.hotspotTickStep(hotspotTickAt, hotspotPlace !== null, Date.now());
  hotspotTickAt = step.lastTickMs;
  if (step.tick) invoke("hotspots_tick", hotspotPlace).catch(() => {});
}

/** Hands the points to the map: the markers with the "Thermik" button, the chosen point always. */
function showHotspots() {
  const on = hotspotsOn();
  FlightMap.setHotspots(on && thermalSettings.enabled ? viewHotspots : [], on ? hotspotChosen : null);
}

/**
 * Asks Rust for the stored points in the view of the map (and so maybe for a request).
 * Called from timers and events that do not wait for it: everything is inside the `try`,
 * so no error (of the map, of drawing, of the call) becomes an unhandled rejection.
 */
async function refreshHotspotsInView() {
  try {
    clearTimeout(hotspotViewTimer);
    hotspotViewTimer = null;
    hotspotViewWaitSince = null;
    const request = ++hotspotViewRequest;
    if (!hotspotsOn()) {
      viewHotspots = [];
      showHotspots();
      return;
    }
    const view = activePage === "map" ? FlightMap.view() : null;
    if (!view) return;
    const points = await invoke("hotspots_in_view", {
      ...view, mapOn: thermalSettings.enabled, layer: hotspotLayer,
    });
    // Switched off, or asked again, while waiting for the answer.
    if (request !== hotspotViewRequest || !hotspotsOn()) return;
    viewHotspots = points;
    showHotspots();
  } catch (error) {
    // Nothing about it is shown (see above); the console keeps a trace.
    console.warn("hotspots_in_view", error);
  }
}

/** After the map moved: asks once it stands still for 500 ms, but at least every 2 s. */
function hotspotsAfterMove() {
  const now = Date.now();
  hotspotViewWaitSince ??= now;
  clearTimeout(hotspotViewTimer);
  if (now - hotspotViewWaitSince >= HOTSPOT_VIEW_MAX_WAIT_MS) {
    refreshHotspotsInView();
    return;
  }
  hotspotViewTimer = setTimeout(refreshHotspotsInView, HOTSPOT_VIEW_DEBOUNCE_MS);
}

/** The stock line on "Thermikassistent". */
async function showHotspotInfo() {
  try {
    $("hotspot-info").textContent = SkyLogic.hotspotInfoText(await invoke("hotspots_info"), new Date());
  } catch {
    // Keeps the line as it was.
  }
}

/** After the settings changed: a tick at once when the points were switched on, the map anew. */
function hotspotSettingsApplied(wasOn) {
  if (hotspotsOn() && !wasOn) {
    hotspotTickAt = null;
    tickHotspots();
  }
  showHotspots();
  refreshHotspotsInView();
}

window.__TAURI__.event.listen("hotspots-changed", () => {
  refreshHotspotsInView();
  if (!$("sub-assistant").hidden) showHotspotInfo();
});

function showThermalSettings() {
  $("thermal").classList.toggle("on", thermalSettings.enabled);
  $("set-thermal-season").value = thermalSettings.season;
  $("set-thermal-daytime").value = thermalSettings.dayTime;
  showRowValues();
  showThermalOpacity();
}

/** The field of the opacity the slider shows: one per light and dark map. */
function thermalOpacityField() {
  return mapLook.dark ? "opacityDark" : "opacityLight";
}

/** Slider for the current look, and both values handed to the map. */
function showThermalOpacity() {
  const percent = thermalSettings[thermalOpacityField()];
  $("thermal-opacity-label").textContent = mapLook.dark ? "Deckkraft (dunkel)" : "Deckkraft (hell)";
  $("set-thermal-opacity").value = percent;
  $("out-thermal-opacity").textContent = percent + " %";
  FlightMap.setThermalOpacity(thermalSettings.opacityLight / 100, thermalSettings.opacityDark / 100);
}

// Counts the calls, so a slow answer cannot overwrite a newer one.
let thermalRequest = 0;

/** Shows the layer that fits now and here, or removes it while the map is off. */
async function refreshThermal() {
  const request = ++thermalRequest;
  if (!thermalSettings.enabled) {
    FlightMap.setThermal(null);
    return;
  }
  const place = lastFix ?? FlightMap.center() ?? { latitude: 47.6, longitude: 11.0 };
  try {
    const tiles = await invoke("thermal_tiles", place);
    // Switched off, or asked again, while waiting for the answer.
    if (thermalSettings.enabled && request === thermalRequest) FlightMap.setThermal(tiles.url);
  } catch (error) {
    console.warn("thermal_tiles", error);
  }
}

async function showThermalSize() {
  try {
    const bytes = await invoke("thermal_cache_size");
    $("thermal-size").textContent = "Gespeichert: " + (bytes / 1e6).toFixed(1) + " MB";
  } catch (error) {
    console.warn("thermal_cache_size", error);
  }
}

$("thermal").addEventListener("click", () => {
  thermalSettings = { ...thermalSettings, enabled: !thermalSettings.enabled };
  saveThermalSettings();
});
$("set-thermal-season").addEventListener("change", (event) => {
  thermalSettings = { ...thermalSettings, season: event.target.value };
  saveThermalSettings();
});
$("set-thermal-daytime").addEventListener("change", (event) => {
  thermalSettings = { ...thermalSettings, dayTime: event.target.value };
  saveThermalSettings();
});
// While sliding the map follows at once; saved when the slider is let go.
$("set-thermal-opacity").addEventListener("input", (event) => {
  thermalSettings = { ...thermalSettings, [thermalOpacityField()]: Number(event.target.value) };
  showThermalOpacity();
});
$("set-thermal-opacity").addEventListener("change", () => saveThermalSettings());
// A second tap within 3 s confirms (`confirm()` shows nothing on iOS, see unpairing).
let clearThermalArmed = null;
function disarmClearThermal() {
  clearTimeout(clearThermalArmed);
  clearThermalArmed = null;
  $("clear-thermal").textContent = "Thermik-Speicher leeren";
  $("clear-thermal").classList.remove("on");
}
$("clear-thermal").addEventListener("click", async () => {
  if (!clearThermalArmed) {
    $("clear-thermal").textContent = "Wirklich löschen?";
    $("clear-thermal").classList.add("on");
    clearThermalArmed = setTimeout(disarmClearThermal, 3000);
    return;
  }
  disarmClearThermal();
  try {
    await invoke("clear_thermal_cache");
  } catch (error) {
    console.warn("clear_thermal_cache", error);
  }
  showThermalSize();
  // The thermal points went with it: the stock line and the markers anew.
  viewHotspots = [];
  showHotspots();
  showHotspotInfo();
  refreshHotspotsInView();
});

// Offline regions win over the online style. The style text is compared so the map is
// only reloaded when something changed.
let onlineStyleUrl = null;
let currentStyle = null;

function showOfflineStyle(variant) {
  offlineVariant = variant;
  showRowValues();
  for (const button of document.querySelectorAll("#offline-style button")) {
    button.classList.toggle("on", button.dataset.style === variant);
  }
}

for (const button of document.querySelectorAll("#offline-style button")) {
  button.addEventListener("click", async () => {
    try {
      await invoke("set_offline_map_style", { style: button.dataset.style });
      await updateMapStyle();
    } catch (error) {
      $("maps-message").textContent = "Nicht übernommen: " + error;
    }
  });
}

// ---- Light or dark ----

let mapLook = { dark: false, relief: false };

function showMapLook() {
  document.documentElement.dataset.theme = mapLook.dark ? "dark" : "light";
  // The shared components follow: dark on the iPhone is the OLED theme.
  document.documentElement.dataset.zgTheme = mapLook.dark ? "oled" : "light";
  for (const button of document.querySelectorAll("#map-look button")) {
    button.classList.toggle("on", (button.dataset.look === "dark") === mapLook.dark);
  }
  for (const button of document.querySelectorAll("#map-relief button")) {
    button.classList.toggle("on", (button.dataset.relief === "on") === mapLook.relief);
  }
  $("map-relief").hidden = !mapLook.dark;
  showRowValues();
  FlightMap.setLook(mapLook);
  // The opacity slider belongs to the look shown now.
  showThermalOpacity();
}

async function saveMapLook(next) {
  const previous = mapLook;
  try {
    await invoke("set_map_look", { look: next });
    mapLook = next;
    showMapLook();
    $("maps-message").textContent = "";
    if (next.dark !== previous.dark) {
      await updateMapStyle();
      // The airspace list shows the colours of the current look.
      loadAirspaces();
    }
  } catch (error) {
    $("maps-message").textContent = "Nicht übernommen: " + error;
  }
}

for (const button of document.querySelectorAll("#map-look button")) {
  button.addEventListener("click", () => {
    saveMapLook({ ...mapLook, dark: button.dataset.look === "dark" });
  });
}
for (const button of document.querySelectorAll("#map-relief button")) {
  button.addEventListener("click", () => {
    saveMapLook({ ...mapLook, relief: button.dataset.relief === "on" });
  });
}

async function updateMapStyle() {
  let style = onlineStyleUrl;
  try {
    const maps = await invoke("offline_maps");
    showOfflineStyle(maps.variant);
    if (maps.style) style = maps.style;
  } catch (error) {
    console.warn("offline_maps", error);
  }
  if (style === null || style === currentStyle) return;
  currentStyle = style;
  // The offline style comes as JSON text, the online one as a URL.
  FlightMap.setStyle(style.startsWith("{") ? JSON.parse(style) : style);
}

$("save-map-style").addEventListener("click", async () => {
  try {
    const url = await invoke("set_map_style", { url: $("set-map-style").value });
    $("set-map-style").value = url;
    onlineStyleUrl = url;
    await updateMapStyle();
    $("maps-message").textContent = "";
  } catch (error) {
    $("maps-message").textContent = "Nicht übernommen: " + error;
  }
});

// ---- Airspaces: OpenAir files in the folder "airspace" ----

// Categories as named in airspace.rs, in the order of the buttons.
const AIRSPACE_CATEGORIES = [
  ["ctr", "CTR"],
  ["controlled", "C / D"],
  ["classE", "E"],
  ["tmz", "TMZ"],
  ["rmz", "RMZ"],
  ["restricted", "Beschränkung (ED-R)"],
  ["prohibited", "Sperrgebiet"],
  ["danger", "Gefahr, Fallschirm"],
  ["gliderSector", "Segelflug"],
  ["reserved", "TRA (Österreich)"],
  ["other", "Sonstige (FIS, LFA)"],
];

let hiddenAirspace = [];

async function loadAirspaces() {
  try {
    showAirspaces(await invoke("airspaces"));
  } catch (error) {
    console.warn("airspaces", error);
    $("airspace-files").textContent = "Lufträume nicht lesbar: " + error;
  }
}

// ---- Airspaces from openAIP ----

let airspaceCountries = [];

async function loadAirspaceCountries() {
  try {
    airspaceCountries = await invoke("airspace_countries");
  } catch (error) {
    console.warn("airspace_countries", error);
  }
  showAirspaceCountries();
}

function showAirspaceCountries() {
  $("airspace-countries").replaceChildren(
    ...airspaceCountries.map((country) => {
      const button = document.createElement("button");
      button.className = "button";
      button.textContent = country.name;
      button.classList.toggle("on", country.selected);
      button.addEventListener("click", () => {
        country.selected = !country.selected;
        showAirspaceCountries();
      });
      return button;
    }),
  );
}

const UPDATE_OUTCOMES = { updated: "neu geladen", unchanged: "aktuell", failed: "fehlgeschlagen" };

$("update-airspaces").addEventListener("click", async () => {
  const button = $("update-airspaces");
  const countries = airspaceCountries.filter((c) => c.selected).map((c) => c.code);
  if (countries.length === 0) {
    $("airspace-update-message").textContent = "Kein Land gewählt.";
    return;
  }
  button.disabled = true;
  $("airspace-update-message").textContent = "Frage openAIP …";
  try {
    const update = await invoke("update_airspaces", { countries });
    showAirspaces(update.airspaces);
    const lines = update.results.map((r) => {
      let line = `${r.name}: ${UPDATE_OUTCOMES[r.outcome] ?? r.outcome}`;
      if (r.airspaces != null) line += ` (${r.airspaces} Lufträume)`;
      if (r.error) line += ` – ${r.error}`;
      return line;
    });
    // The same country as an old OpenAir file and as an openAIP export would warn twice.
    const names = update.airspaces.files.map((f) => f.name);
    const doubled = countries.filter(
      (code) => names.includes(code + "_asp.geojson") && names.some((n) => n.startsWith(code + "_asp") && n.endsWith(".txt")),
    );
    if (doubled.length > 0) {
      lines.push("Doppelt vorhanden (bitte die .txt-Datei löschen): " + doubled.join(", ").toUpperCase());
    }
    $("airspace-update-message").textContent = lines.join(" · ");
  } catch (error) {
    $("airspace-update-message").textContent = "Aktualisieren fehlgeschlagen: " + error;
  }
  button.disabled = false;
});

function showAirspaces(result) {
  hiddenAirspace = result.hidden;
  FlightMap.setAirspaceHidden(hiddenAirspace);
  FlightMap.setAirspaces(result.geojson);
  showAirspaceFiles(result.files);
  showAirspaceCategories();
}

// ---- Tapping the map lists the airspaces at that place ----

let airspaceRequest = 0; // answers to older taps are dropped

async function showAirspacesAt(latitude, longitude) {
  const request = ++airspaceRequest;
  let found;
  try {
    found = await invoke("airspaces_at", { latitude, longitude });
  } catch (error) {
    console.warn("airspaces_at", error);
    return;
  }
  if (request !== airspaceRequest) return;
  // Only what the map shows.
  found = found.filter((airspace) => !hiddenAirspace.includes(airspace.category));
  FlightMap.markTap(latitude, longitude);
  const list = $("airspace-info-list");
  if (found.length === 0) {
    list.textContent = "Hier ist kein angezeigter Luftraum.";
  } else {
    list.replaceChildren(...found.map(airspaceEntry));
  }
  $("airspace-info").hidden = false;
}

function airspaceEntry(airspace) {
  const element = document.createElement("div");
  element.className = "airspace-entry";
  element.style.borderColor = FlightMap.airspaceColor(airspace.category);
  const kind = AIRSPACE_CATEGORIES.find(([category]) => category === airspace.category);
  const parts = [kind ? kind[1] : airspace.category];
  if (airspace.class && airspace.class !== "UNC") parts.push("Klasse " + airspace.class);
  const lines = [parts.join(" · "), airspace.lower + " bis " + airspace.upper];
  const radio = [airspace.frequency, airspace.station].filter(Boolean).join(" · ");
  if (radio) lines.push(radio);
  const name = document.createElement("div");
  name.textContent = airspace.name || "(ohne Namen)";
  element.append(
    name,
    ...lines.map((line) => {
      const small = document.createElement("small");
      small.textContent = line;
      return small;
    }),
  );
  return element;
}

function closeAirspaceInfo() {
  airspaceRequest++;
  $("airspace-info").hidden = true;
  FlightMap.markTap(null);
}

$("close-airspace-info").addEventListener("click", closeAirspaceInfo);

function showAirspaceFiles(files) {
  airspaceFileList = files;
  showRowValues();
  $("airspace-none").hidden = files.length > 0;
  $("airspace-files").replaceChildren(
    ...files.map((file) => {
      let facts;
      if (file.error) {
        facts = "Nicht lesbar: " + file.error;
      } else {
        const parts = [file.airspaces + " Lufträume"];
        if (file.issueCount > 0) parts.push(file.issueCount + " übersprungen oder unklar");
        facts = parts.join(" · ");
      }
      const details = [];
      if (file.issues.length > 0) {
        // The details are in English (from the parser); they are meant for checking a file.
        const messages = document.createElement("details");
        const summary = document.createElement("summary");
        summary.textContent = "Meldungen";
        const list = document.createElement("pre");
        list.className = "issues";
        list.textContent = file.issues.join("\n");
        messages.append(summary, list);
        details.push(messages);
      }
      return listRow("airspace", {
        key: file.name,
        title: file.name,
        facts,
        details,
        actions: [deleteAirspaceButton(file.name)],
      });
    }),
  );
}

// "Ausblenden" hides a region from the map without deleting it; "Einblenden" brings it back.
function shownButton(region) {
  const button = document.createElement("button");
  button.className = "button region-shown";
  button.textContent = region.enabled ? "Ausblenden" : "Einblenden";
  button.addEventListener("click", async () => {
    button.disabled = true;
    try {
      await invoke("set_region_enabled", { id: region.id, enabled: !region.enabled });
    } catch (error) {
      $("regions-message").textContent = "Fehler: " + error;
    }
    // Set the style again even if it reads the same: a region inside the bounds of
    // another changes neither the bounds nor the attribution, but its tiles.
    currentStyle = null;
    await updateMapStyle();
    refreshRegions();
  });
  return button;
}

// Deleting cannot be undone, so it takes two taps (as for flights).
function deleteAirspaceButton(name) {
  return deleteAction(async () => {
    try {
      showAirspaces(await invoke("delete_airspace_file", { name }));
    } catch (error) {
      $("airspace-files").prepend("Löschen fehlgeschlagen: " + error);
    }
  });
}

function showAirspaceCategories() {
  $("airspace-categories").replaceChildren(
    ...AIRSPACE_CATEGORIES.map(([category, label]) => {
      const button = document.createElement("button");
      button.className = "button";
      button.textContent = label;
      button.classList.toggle("on", !hiddenAirspace.includes(category));
      button.addEventListener("click", async () => {
        const hidden = hiddenAirspace.includes(category)
          ? hiddenAirspace.filter((name) => name !== category)
          : hiddenAirspace.concat([category]);
        try {
          hiddenAirspace = await invoke("set_hidden_airspace", { hidden });
          FlightMap.setAirspaceHidden(hiddenAirspace);
          showAirspaceCategories();
        } catch (error) {
          $("airspace-update-message").textContent = "Nicht übernommen: " + error;
        }
      });
      return button;
    }),
  );
}

// ---- Regions: installed and on offer from ZeroGrid Base ----
//
// The list comes from Rust in two steps: at once with only the installed regions, then
// with the catalogs of the desktop and the server, read at the same time, which can
// take up to 5 s if one of them is not reachable.
// Downloads run in Rust; their progress comes as the event "region-download".

let regionList = { source: "", catalogError: null, serverSource: "", serverError: null, regions: [] };
let regionRequest = 0; // answers to older requests are dropped
let catalogShown = false; // the list already holds what Base or the server offers
let serverRead = false; // the catalog of the server was read without an error
const downloadProgress = new Map(); // region id -> { done, total }
const progressViews = new Map(); // region id -> { bar, text } of the shown list

const megabytes = (bytes) => `${Math.round(bytes / 1e6)} MB`;

// Versions are build times like "202611181120".
function versionDate(version) {
  const m = /^(\d{4})(\d{2})(\d{2})/.exec(version ?? "");
  return m ? `${m[3]}.${m[2]}.${m[1]}` : version;
}

// `withCatalog: false` reads only the installed regions and never the network.
async function refreshRegions(withCatalog = true) {
  const request = ++regionRequest;
  // Without the catalog only the first time: later the list would shrink for a moment.
  for (const catalog of catalogShown ? [true] : [false, true]) {
    if (catalog && (!withCatalog || !(regionList.source || regionList.serverSource))) break;
    if (catalog) {
      $("regions-message").textContent =
        regionList.source && regionList.serverSource ? "Suche Desktop und Server …"
        : regionList.source ? "Suche den Desktop …" : "Suche den Server …";
    }
    try {
      const list = await invoke("map_regions", { catalog });
      if (request !== regionRequest) return;
      regionList = list;
      // Shown once at least one source was read: away from home Base is down while
      // the server answers, and its offers must not vanish on every refresh.
      if (catalog) {
        catalogShown = (!!list.source && !list.catalogError) || (!!list.serverSource && !list.serverError);
        serverRead = !!list.serverSource && !list.serverError;
      }
      showRegionList();
    } catch (error) {
      if (request !== regionRequest) return;
      $("regions-message").textContent = "Fehler: " + error;
      return;
    }
  }
}

function showRegionList() {
  const { regions, source, catalogError, serverSource, serverError } = regionList;
  showRowValues();
  progressViews.clear();
  $("regions").replaceChildren(...regions.map(regionElement));
  $("regions-none").hidden = regions.length > 0;
  let message = "";
  if (catalogError) {
    message = "Desktop nicht erreichbar. Läuft die Freigabe in ZeroGrid Base? (" + catalogError + ")";
  } else if (source && !serverError && !regions.some((region) => region.state !== "installed")) {
    message = serverSource
      ? "Verbunden. Desktop und Server bieten keine neueren Regionen an."
      : "Verbunden. Der Desktop bietet keine neueren Regionen an.";
  } else if (serverSource && !source && !serverError &&
             !regions.some((region) => region.state !== "installed")) {
    message = "Verbunden. Der Server bietet keine neueren Regionen an.";
  }
  $("regions-message").textContent = message;
  $("server-message").hidden = !serverError;
  $("server-message").textContent = serverError ? "(" + serverError + ")" : "";
  showConnections();
}

/** The one mark of a region, by rank; an installed, current, shown region has none. */
function regionMark(region) {
  if (region.state === "downloading") return "wird geladen";
  if (region.state === "updateAvailable") return "Update verfügbar";
  if (region.installedVersion && !region.enabled) return "ausgeblendet";
  if (region.state === "available") return "verfügbar";
  return null;
}

// Built with DOM calls instead of innerHTML: names come from the network.
function regionElement(region) {
  const parts = [megabytes(region.sizeBytes)];
  if (region.installedVersion) parts.push("Stand " + versionDate(region.installedVersion));
  if (region.state === "updateAvailable") parts.push("neu: " + versionDate(region.version));
  const hidden = Boolean(region.installedVersion) && !region.enabled;

  const progress = [];
  const actions = [];
  if (region.state === "downloading") {
    // Something under way shows in the row itself, with the one button a row may have.
    const bar = document.createElement("progress");
    bar.max = 1;
    const text = document.createElement("div");
    text.className = "zg-list-facts";
    progressViews.set(region.id, { bar, text });
    progress.push(bar, text, regionButton("Abbrechen", () => invoke("cancel_region_download", { id: region.id })));
  } else {
    if (region.state === "available" || region.state === "updateAvailable") {
      const label = region.state === "available" ? "Laden" : "Aktualisieren";
      const load = regionButton(label, () => startDownload(region));
      load.classList.add("primary");
      actions.push(load);
    }
    if (region.installedVersion) actions.push(shownButton(region), deleteButton(region));
  }
  const element = listRow("regions", {
    key: region.id,
    title: region.name,
    facts: parts.join(" · "),
    mark: regionMark(region),
    dimmed: hidden,
    className: "region" + (hidden ? " region-hidden" : ""),
    progress,
    actions,
  });
  if (region.state === "downloading") showProgress(region.id);
  return element;
}

function regionButton(label, action) {
  const button = document.createElement("button");
  button.className = "button";
  button.textContent = label;
  button.addEventListener("click", async () => {
    try {
      await action();
    } catch (error) {
      $("regions-message").textContent = "Fehler: " + error;
    }
  });
  return button;
}

// Deleting cannot be undone, so it takes two taps (as for flights).
function deleteButton(region) {
  return deleteAction(async () => {
    try {
      await invoke("delete_region", { id: region.id });
    } catch (error) {
      $("regions-message").textContent = "Löschen fehlgeschlagen: " + error;
    }
    await updateMapStyle();
    refreshRegions();
  });
}

// Finding the source reads the catalogs again, which takes up to 5 s when one of them
// is not reachable: the row shows "wird geladen" at once and goes back if that fails.
async function startDownload(region) {
  const before = region.state;
  downloadProgress.set(region.id, { done: 0, total: region.sizeBytes });
  region.state = "downloading";
  showRegionList();
  try {
    await invoke("download_region", { id: region.id });
  } catch (error) {
    // A download of this region already runs: the row rightly says so.
    if (String(error).includes("already being downloaded")) return;
    downloadProgress.delete(region.id);
    const shown = regionList.regions.find((r) => r.id === region.id);
    if (shown && shown.state === "downloading") shown.state = before;
    showRegionList();
    throw error;
  }
}

function showProgress(id) {
  const view = progressViews.get(id);
  const progress = downloadProgress.get(id);
  if (!view || !progress) return;
  const share = progress.total > 0 ? progress.done / progress.total : 0;
  view.bar.value = share;
  view.text.textContent =
    `${Math.floor(share * 100)} % · ${megabytes(progress.done)} von ${megabytes(progress.total)}`;
}

const DOWNLOAD_ERRORS = {
  region_download: "Verbindung unterbrochen. Nochmal laden setzt den Download fort.",
  region_checksum: "Eine Datei kam beschädigt an und wurde verworfen. Bitte nochmal laden.",
  region_io: "Konnte nicht gespeichert werden (Speicher voll?).",
};

window.__TAURI__.event.listen("region-download", async ({ payload }) => {
  const { region, done, total, state } = payload;
  if (state === "running") {
    downloadProgress.set(region, { done, total });
    if (progressViews.has(region)) {
      showProgress(region);
    } else {
      refreshRegions();
    }
    return;
  }
  downloadProgress.delete(region);
  const name = regionList.regions.find((r) => r.id === region)?.name ?? region;
  if (state === "done") {
    // The new region shows on the map at once.
    await updateMapStyle();
  }
  await refreshRegions();
  if (state === "done") {
    $("regions-message").textContent = `${name} ist geladen.`;
  } else if (state === "cancelled") {
    $("regions-message").textContent = `Laden von ${name} abgebrochen; es geht beim nächsten Laden weiter.`;
  } else {
    $("regions-message").textContent =
      `${name}: ${DOWNLOAD_ERRORS[payload.errorCode] ?? payload.error}`;
  }
});

async function connectMapSource() {
  try {
    const source = await invoke("set_map_source", { source: $("set-map-source").value });
    $("set-map-source").value = source;
    regionList.source = source;
    catalogShown = false;
    $("base-address").hidden = true;
    showConnections();
    refreshRegions();
  } catch (error) {
    $("pairing-message").textContent = "Nicht übernommen: " + error;
  }
}

$("connect-map-source").addEventListener("click", connectMapSource);

// The server has no QR code: its address is typed. Blank removes it.
$("connect-map-server").addEventListener("click", async () => {
  try {
    const source = await invoke("set_map_server", { source: $("set-map-server").value });
    $("set-map-server").value = source;
    regionList.serverSource = source;
    regionList.serverError = null;
    catalogShown = false;
    serverRead = false;
    $("server-address").hidden = true;
    showConnections();
    refreshRegions();
    // Another server: an account at the old one is gone; the new one may have accounts.
    accountAvailable = false;
    accountAsked = false;
    loadAccount();
  } catch (error) {
    $("server-message").hidden = false;
    $("server-message").textContent = "Server nicht übernommen: " + error;
  }
});

let scannerAvailable = false;

/** The scanner is a native part of the iPhone app; elsewhere the buttons stay hidden. */
async function showQrScanner() {
  try {
    scannerAvailable = (await invoke("permissions")).native;
    showAccount();
  } catch (error) {
    console.warn("permissions", error);
  }
}

// ---- Polling ----
//
// The web view is paused while the screen is locked; that is fine, because everything
// important runs in Rust. After unlocking, polling simply resumes and the track
// request below fetches all points recorded in the meantime.

async function pollStatus() {
  try {
    const status = await invoke("status");
    if (status && !running) setRunning(true);
    render(status);
  } catch (error) {
    $("info").textContent = "Fehler: " + error;
  }
}

async function pollTrack() {
  if (!running) return;
  try {
    const points = await invoke("track", { from: FlightMap.trackLength() });
    if (points.length > 0) FlightMap.addTrackPoints(points);
  } catch (error) {
    console.warn("track", error);
  }
}

async function init() {
  render(null);
  settings = await invoke("get_settings");
  showSettingValues();
  warningSettings = await invoke("get_warning_settings");
  showWarningSettings();
  onlineStyleUrl = await invoke("get_map_style");
  $("set-map-style").value = onlineStyleUrl;
  $("set-map-source").value = await invoke("get_map_source");
  $("set-map-server").value = await invoke("get_map_server");
  mapLook = await invoke("get_map_look");
  showMapLook();
  showQrScanner();
  await loadPairedBase();
  // The account, then a round as the app opens.
  loadAccount().then(() => syncRound(false));
  thermalSettings = await invoke("get_thermal_map");
  showThermalSettings();
  refreshThermal();
  showThermalSize();
  // The desktop is asked only when the settings are opened: on iOS the first
  // connection asks for the local network permission.
  await updateMapStyle();
  refreshRegions(false);
  loadAirspaces();
  loadAirspaceCountries();
  checkPermissions();
  checkInterrupted();
  // Also catches the answers to the permission dialogs iOS shows on the first start.
  setInterval(checkPermissions, 5000);
  setInterval(pollStatus, 200);
  setInterval(pollTrack, 1000);
  // Regular rounds while the app is visible and stopped.
  setInterval(() => {
    if (!document.hidden && !running) syncRound(false);
  }, SYNC_TICK_MS);
  // "abgeglichen vor 2 Minuten" stays true.
  setInterval(showAccount, 30000);
  // Season and time of day change slowly; this only does work while the map is on.
  setInterval(() => {
    if (thermalSettings.enabled) refreshThermal();
  }, 60000);
}

init().catch((error) => {
  $("info").textContent = "Fehler beim Start: " + error;
});
