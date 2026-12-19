/**
 * The 3D replay of a flight in Base, as the last part of OUTDOOR_SELFTEST_FLIGHTMAP: the
 * button (grey without ground), opening, playing, the two camera modes with real mouse,
 * wheel and keyboard events on the map, the time slider, a click into the profile, a change
 * of the map style, leaving it and that nothing is drawn at rest. Results go into the report
 * of the flight map test.
 */
import { barAction, checksInto, clickElement, openSection, openTour, openView, pressKey, selectRow, sleep, until } from "./diagnostics";
import { t } from "./i18n";
import type { MapView } from "./map";
import type { ReplayBar } from "./replay-bar";

/** The region of the fixtures that holds the ground below the flight. */
const REGION = "mini";
const LAYER = "replay-flight";
const SOURCE = "replay-dem";

export interface ReplayTools {
  view: MapView;
  replay: ReplayBar;
  /** The imported flight `sylvenstein.igc`. */
  flight: string;
}

const el = <T extends HTMLElement = HTMLElement>(id: string) => document.getElementById(id) as T;

/** Metres between two places, on a sphere. */
function metres(a: { lat: number; lon: number }, b: { lat: number; lon: number }): number {
  const rad = Math.PI / 180;
  const dLat = (b.lat - a.lat) * rad;
  const dLon = (b.lon - a.lon) * rad;
  const h = Math.sin(dLat / 2) ** 2 + Math.cos(a.lat * rad) * Math.cos(b.lat * rad) * Math.sin(dLon / 2) ** 2;
  return 2 * 6_371_000 * Math.asin(Math.sqrt(h));
}

export async function replaySelfTest({ view, replay, flight }: ReplayTools, report: Record<string, unknown>): Promise<void> {
  const run = checksInto(report);
  const map = view.map;
  const canvas = map.getCanvas();
  const button = () => el<HTMLButtonElement>("flight-replay");
  const time = () => el<HTMLInputElement>("replay-time");
  const barShown = () => !el("replay-bar").hidden;
  const playing = () => replay.state?.playing === true;
  const atRest = () => until("map at rest", () => !map.isMoving(), 8000);
  /** Where the screen points to is where the glider is, within 5 m. */
  const centred = () => {
    const moment = replay.state?.moment;
    if (!moment) return false;
    const { lng, lat } = map.getCenter();
    return metres({ lat, lon: lng }, moment) < 5;
  };
  const middle = () => {
    const box = canvas.getBoundingClientRect();
    return { x: box.left + box.width / 2, y: box.top + box.height / 2 };
  };
  /** A drag across the map with the left (0) or right (2) mouse button, in small steps as a hand moves. */
  const drag = async (which: 0 | 2, dx: number, dy: number) => {
    const { x, y } = middle();
    const buttons = which === 0 ? 1 : 2;
    const at = (f: number) => ({ clientX: x + dx * f, clientY: y + dy * f, bubbles: true, cancelable: true, button: which });
    canvas.dispatchEvent(new MouseEvent("mousedown", { ...at(0), buttons }));
    for (let step = 1; step <= 12; step++) {
      await sleep(20);
      canvas.dispatchEvent(new MouseEvent("mousemove", { ...at(step / 12), buttons }));
    }
    await sleep(20);
    canvas.dispatchEvent(new MouseEvent("mouseup", { ...at(1), buttons: 0 }));
  };
  /** A key pressed on the map, as after a click into it. */
  const keyOnMap = (key: string, repeat = false) =>
    canvas.dispatchEvent(new KeyboardEvent("keydown", { key, repeat, bubbles: true, cancelable: true }));
  const setRegionShown = async (shown: boolean) => {
    await openSection("maps-regions");
    await selectRow("region-list", REGION);
    await barAction(shown ? "unhide" : "hide");
    await openView("tours");
    await openTour(flight);
  };
  /** The map as it was before an opening, to compare after closing. */
  let before = { pitch: 0, maxPitch: 0 };
  const open = async () => {
    await openTour(flight);
    await until("replay button active", () => !button().hidden && !button().disabled, 5000);
    await atRest();
    before = { pitch: map.getPitch(), maxPitch: map.getMaxPitch() };
    clickElement(button());
    await until("replay open", () => barShown() && replay.isOpen, 10_000);
  };
  /** The map is as before the opening: no bar, no terrain, no source, old pitch and maximum. */
  const closedAsBefore = () =>
    !barShown() &&
    map.getTerrain() === null &&
    !map.getSource(SOURCE) &&
    !map.getLayer(LAYER) &&
    Math.abs(map.getPitch() - before.pitch) < 0.5 &&
    map.getMaxPitch() === before.maxPitch;

  await openView("tours");

  await run("replay_button", async () => {
    await openTour(flight);
    await until("replay button", () => !button().hidden, 5000);
    const active = !button().disabled;
    await setRegionShown(false);
    await until("replay button grey", () => button().disabled, 5000);
    const why = t("replay.no_terrain");
    const grey = el("flight-replay-reason").textContent === why && button().title === why;
    await setRegionShown(true);
    await until("replay button active again", () => !button().disabled, 5000);
    return active && grey && el("flight-replay-reason").textContent === "";
  });

  await run("replay_opens", async () => {
    await open();
    return map.getTerrain() !== null && map.getLayer(LAYER) !== undefined && map.getPitch() > 60;
  });

  await run("replay_plays", async () => {
    const startTime = Number(time().value);
    const startValues = el("replay-values").textContent;
    clickElement(el("replay-play"));
    await until("playing", playing, 2000);
    await sleep(1000);
    const moved = Number(time().value) > startTime && el("replay-values").textContent !== startValues;
    keyOnMap(" ");
    const paused = !playing();
    // A held space bar repeats the key: it must not start again.
    keyOnMap(" ", true);
    keyOnMap(" ", true);
    await sleep(100);
    return moved && paused && !playing() && el("replay-play").textContent === t("replay.play");
  });

  await run("replay_follow_zoom", async () => {
    clickElement(el("replay-play"));
    await until("playing", playing, 2000);
    await atRest();
    const zoom = map.getZoom();
    const { x, y } = middle();
    for (let i = 0; i < 5; i++) {
      canvas.dispatchEvent(
        new WheelEvent("wheel", { deltaY: -100, deltaMode: 0, clientX: x, clientY: y, bubbles: true, cancelable: true }),
      );
      await sleep(50);
    }
    await sleep(300);
    await atRest();
    // One more played frame after the gesture.
    await sleep(100);
    return map.getZoom() > zoom + 0.1 && replay.state?.camera === "follow" && playing() && centred();
  });

  await run("replay_follow_rotate", async () => {
    const bearing = map.getBearing();
    await drag(2, 200, 0);
    await atRest();
    return Math.abs(map.getBearing() - bearing) > 5 && replay.state?.camera === "follow";
  });

  await run("replay_pan_frees", async () => {
    clickElement(el("replay-play"));
    await until("paused", () => !playing(), 2000);
    await atRest();
    const bearing = map.getBearing();
    const zoom = map.getZoom();
    await drag(0, 150, 80);
    const freed = el("replay-free").getAttribute("aria-pressed") === "true";
    const away = !centred();
    await atRest();
    clickElement(el("replay-follow"));
    await atRest();
    const back = el("replay-follow").getAttribute("aria-pressed") === "true" && centred();
    const same = Math.abs(map.getBearing() - bearing) < 0.5 && Math.abs(map.getZoom() - zoom) < 0.01;
    return (freed && away && back && same) || { freed, away, back, same, zoom: [zoom, map.getZoom()] };
  });

  await run("replay_slider", async () => {
    clickElement(el("replay-play"));
    await until("playing", playing, 2000);
    const slider = time();
    slider.focus();
    // A key made by a script moves no slider by itself; this does what the browser would.
    if (slider.dispatchEvent(new KeyboardEvent("keydown", { key: "End", bubbles: true, cancelable: true }))) {
      slider.value = slider.max;
      slider.dispatchEvent(new Event("input", { bubbles: true }));
      slider.dispatchEvent(new Event("change", { bubbles: true }));
    }
    await until("stopped at the end", () => !playing(), 3000);
    const atEnd = slider.value === slider.max && el("replay-play").textContent === t("replay.play");
    clickElement(el("replay-play"));
    await until("playing", playing, 2000);
    const fromStart = (replay.state?.ms ?? Infinity) < Number(slider.max) * 0.05;
    clickElement(el("replay-play"));
    await until("paused", () => !playing(), 2000);
    return atEnd && fromStart;
  });

  await run("replay_profile", async () => {
    const svg = document.querySelector<SVGSVGElement>("#flight-chart svg");
    if (!svg) return "no profile";
    clickElement(svg as unknown as HTMLElement);
    await sleep(200);
    const share = Number(time().value) / Number(time().max);
    const mark = document.querySelector("#flight-chart .mark")?.getAttribute("visibility") === "visible";
    return (Math.abs(share - 0.5) <= 0.05 && mark) || { share, mark };
  });

  await run("replay_style_change", async () => {
    const choice = el<HTMLSelectElement>("map-style");
    const first = choice.value;
    const other = [...choice.options].map((option) => option.value).find((value) => value !== first && value !== "online");
    if (!other) return "only one map style";
    const change = async (value: string) => {
      const loaded = new Promise<void>((resolve) => map.once("style.load", () => resolve()));
      choice.value = value;
      choice.dispatchEvent(new Event("change", { bubbles: true }));
      await loaded;
      await until("terrain again", () => map.getTerrain() !== null && map.getLayer(LAYER) !== undefined, 5000);
      return map.getSource(SOURCE) !== undefined && barShown();
    };
    // There and back, so that later pictures of the same data folder show the style from before.
    return (await change(other)) && (await change(first));
  });

  await run("replay_leaves", async () => {
    clickElement(el("replay-play"));
    await until("playing", playing, 2000);
    await openView("maps");
    await until("replay closed", () => !barShown(), 3000);
    const bySection = closedAsBefore();
    await openView("tours");
    await open();
    pressKey("Escape");
    await until("replay closed", () => !barShown(), 3000);
    return (bySection && closedAsBefore()) || { bySection, byEscape: closedAsBefore() };
  });

  await run("replay_idle", async () => {
    await open();
    await atRest();
    await new Promise<void>((resolve) => {
      map.once("idle", () => resolve());
      map.triggerRepaint();
    });
    let renders = 0;
    const count = () => renders++;
    map.on("render", count);
    await sleep(1000);
    map.off("render", count);
    return renders === 0 || `${renders} render events at rest`;
  });

  clickElement(el("replay-close"));
  await until("replay closed", () => !barShown(), 3000);
}
