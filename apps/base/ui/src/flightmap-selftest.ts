/**
 * OUTDOOR_SELFTEST_FLIGHTMAP=<folder>: the flight map in Base. The folder is `fixtures` of
 * the repository. Goes through the automatic switch, the airspaces (hint, drawing, popup) and
 * the order of clicks with real mouse events, then the 3D replay of the imported flight
 * (replay-selftest.ts), reports, exits.
 */
import { invoke } from "@tauri-apps/api/core";
import { api } from "./api";
import { checksInto, clickElement, openTour, openView, sleep, text, until } from "./diagnostics";
import type { AirspacePanel } from "./airspace";
import { AUTO_CASES, autoStyle } from "./flight-map";
import { t } from "./i18n";
import type { MapView } from "./map";
import type { RegionsPanel } from "./regions";
import type { ReplayBar } from "./replay-bar";
import { replaySelfTest } from "./replay-selftest";
import type { ToursPanel } from "./tours";

const STYLE_KEY = "outdoor.map-style";
/** The middle of the invented control zone, inside the mini region (which has no tiles at zoom 14). */
const CENTRE = { lat: 47.575, lon: 11.547 };

const el = <T extends HTMLElement = HTMLElement>(id: string) => document.getElementById(id) as T;
const style = () => el<HTMLSelectElement>("map-style").value;

export interface FlightMapTools {
  view: MapView;
  tours: ToursPanel;
  regions: RegionsPanel;
  airspace: AirspacePanel;
  replay: ReplayBar;
  dir: string;
}

export async function flightMapSelfTest({ view, tours, regions, airspace, replay, dir }: FlightMapTools): Promise<void> {
  const report: Record<string, unknown> = {};
  const run = checksInto(report);
  const idle = async () => {
    await until("map at rest", () => !view.map.isMoving());
    await new Promise<void>((resolve) => {
      view.map.once("idle", () => resolve());
      view.map.triggerRepaint();
    });
  };
  /** A click on the map with real mouse events. */
  const clickMap = (at: { lat: number; lon: number }) => {
    const canvas = view.map.getCanvas();
    const box = canvas.getBoundingClientRect();
    const { x, y } = view.map.project([at.lon, at.lat]);
    const mouse = { clientX: box.left + x, clientY: box.top + y, bubbles: true, button: 0 };
    canvas.dispatchEvent(new MouseEvent("mousedown", { ...mouse, buttons: 1 }));
    canvas.dispatchEvent(new MouseEvent("mouseup", mouse));
    canvas.dispatchEvent(new MouseEvent("click", mouse));
  };
  const flightIds = async () => (await api.toursOverview()).flights.map((flight) => flight.id);
  const select = async (id: string) => {
    await openTour(id);
    await until("flight shown", () => tours.selected()?.record.id === id);
  };
  const importFlight = async (path: string) => {
    const before = await flightIds();
    await tours.importPaths([path]);
    await until("flight imported", () => document.querySelectorAll("#track-list li[data-id]").length > before.length);
    return (await flightIds()).find((id) => !before.includes(id))!;
  };
  const styleIs = (wanted: string) => until(`style ${wanted}`, () => style() === wanted, 5000);
  try {
    await run("auto_cases", async () => {
      const wrong = AUTO_CASES.filter((one) => {
        const got = autoStyle(one.state, one.input);
        return got.style !== one.style || JSON.stringify(got.state) !== JSON.stringify(one.after);
      });
      return wrong.length === 0 || wrong.map((one) => one.name);
    });

    await openView("maps");
    el<HTMLDetailsElement>("map-menu").open = true;
    await run("airspace_none_hint", async () => {
      if (el<HTMLInputElement>("airspace-toggle").checked) throw new Error("airspaces were on at the start");
      clickElement(el("airspace-toggle"));
      await until("hint", () => !el("airspace-none").hidden, 5000);
      // The link leads to the page of the airspaces.
      clickElement(el("airspace-load"));
      await until("airspace page", () => !el("view-maps-airspace").hidden, 5000);
      return text("view-title") === t("title.maps-airspace");
    });

    await invoke("selftest_flightmap_prepare", { fixtures: dir });
    await regions.refresh();
    await airspace.refresh();
    await until("region installed", () => el("map-style").querySelectorAll("option").length > 0);
    view.map.jumpTo({ center: [CENTRE.lon, CENTRE.lat], zoom: 12 });
    await idle();

    await run("airspace_drawn", async () => {
      await until("airspace drawn", () => view.map.queryRenderedFeatures({ layers: ["airspace-line"] }).length > 0, 8000);
      return el("airspace-none").hidden;
    });

    await run("popup", async () => {
      clickMap(CENTRE);
      await until("popup", () => document.querySelector(".airspace-popup") !== null, 5000);
      const shown = document.querySelector(".airspace-popup")!.textContent ?? "";
      return (
        shown.includes("Teststein CTR") &&
        shown.includes("von GND bis 3500 ft (1070 m)") &&
        shown.includes(t("airspace.explain.ctr")) &&
        !shown.includes("Testinformation")
      );
    });

    await run("planning_wins", async () => {
      await openView("plan");
      // Switching the section closed the popup of the step before.
      const closedBySection = document.querySelector(".airspace-popup") === null;
      const markers = () => document.querySelectorAll(".waypoint-marker").length;
      const before = markers();
      clickElement(el("route-edit"));
      await sleep(200);
      clickMap(CENTRE);
      await until("waypoint added", () => markers() === before + 1, 5000);
      await sleep(400);
      const popup = document.querySelector(".airspace-popup") !== null;
      clickElement(el("route-edit"));
      clickElement(el("route-clear"));
      return !popup && closedBySection;
    });

    const savedStyle = localStorage.getItem(STYLE_KEY);
    let sylvenstein = "";
    await openView("tours");
    await run("auto_switch", async () => {
      sylvenstein = await importFlight(`${dir}/flights-map/sylvenstein.igc`);
      await select(sylvenstein);
      await styleIs("flying");
      const label = el<HTMLSelectElement>("map-style").selectedOptions[0]?.textContent;
      const kept = localStorage.getItem(STYLE_KEY) === savedStyle;
      await openView("maps");
      await styleIs("topo");
      await openView("tours");
      await styleIs("flying");
      return label === t("maps.style.flying") && kept;
    });

    await run("outside_regions", async () => {
      const gaggle = await importFlight(`${dir}/flights/gaggle.igc`);
      el("message").textContent = "";
      await select(gaggle);
      await styleIs("topo");
      await sleep(300);
      return !text("message").includes(t("maps.no_region"));
    });

    await run("hand_wins", async () => {
      await select(sylvenstein);
      await styleIs("flying");
      const choice = el<HTMLSelectElement>("map-style");
      choice.value = "topo";
      choice.dispatchEvent(new Event("change", { bubbles: true }));
      await sleep(500);
      const stays = style() === "topo" && localStorage.getItem(STYLE_KEY) === "topo";
      await select((await flightIds()).find((id) => id !== sylvenstein)!);
      await select(sylvenstein);
      await styleIs("flying");
      return stays;
    });

    await run("toggle_off", async () => {
      clickElement(el("auto-flying"));
      await styleIs("topo");
      return !el<HTMLInputElement>("auto-flying").checked;
    });

    // A tour that is no flight, near the flight, for leaving the replay by another tour.
    const trackIds = async () => (await api.toursOverview()).tracks.map((track) => track.id);
    const tracksBefore = await trackIds();
    await tours.importPaths([`${dir}/gpx/real/tour_sylvensteinsee.gpx`]);
    const tour = (await trackIds()).find((id) => !tracksBefore.includes(id));
    if (tour === undefined) throw new Error("tour not imported");
    await replaySelfTest({ view, replay, flight: sylvenstein, tour }, report);
    report.ok = Object.values(report).every((value) => value === true);
  } catch (e) {
    report.ok = false;
    report.error = String(e);
    report.message = text("message");
  }
  await api.probeReport(report);
}
