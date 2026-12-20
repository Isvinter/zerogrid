// The map page: base map, flown track and own position.
//
// The map only draws. Position and track come from Rust (see app.js), so nothing is
// lost while the web view is paused with the screen locked: after unlocking, the
// missing track points are simply fetched.

"use strict";

const FlightMap = (() => {
  // Shown when the configured style cannot be loaded (e.g. no network): a plain
  // background, so that track and position are still visible.
  const emptyStyle = () => ({
    version: 8,
    sources: {},
    layers: [
      { id: "background", type: "background", paint: { "background-color": themeColors().fallback } },
    ],
  });
  const TRACK_SOURCE = "track";
  const SAVED_SOURCE = "saved-flight";
  const AIRSPACE_SOURCE = "airspace";
  const LANDING_SOURCE = "landing";
  const THERMAL_SOURCE = "thermals";
  // The thermals of the current flight (points with the mean climb), not the kk7 tiles.
  const FLIGHT_THERMALS = "flight-thermals";
  // The thermal points of kk7 (one source): small markers, and a ring around the point the
  // assist row shows.
  const HOTSPOTS = "kk7-hotspots";
  const HOTSPOT_RING = HOTSPOTS + "-chosen";
  const KK7_ATTRIBUTION = "Thermik © thermal.kk7.ch (CC BY-NC-SA 4.0)";
  // How far inside the map edge a landing point must lie to count as visible, in px.
  const EDGE_INSET = 20;

  // Airspace colours by category (set in Rust, see airspace.rs), after the usual chart
  // conventions: red for restricted and control zones, blue for controlled airspace,
  // orange for danger areas, green for areas reserved for gliding and paragliding.
  const AIRSPACE_COLORS = {
    ctr: "#d4145a",
    controlled: "#1f4fbf",
    classE: "#5a7fc0",
    restricted: "#c01818",
    danger: "#d46a00",
    prohibited: "#7a0000",
    tmz: "#6a3fa0",
    rmz: "#2e7f8b",
    gliderSector: "#a68400",
    reserved: "#1d8a3a",
    other: "#808080",
  };
  // The same hue per category, bright enough to read on a black map.
  const AIRSPACE_COLORS_DARK = {
    ctr: "#ff5c9a",
    controlled: "#6f9bff",
    classE: "#8fb0e8",
    restricted: "#ff6b6b",
    danger: "#ff9a33",
    prohibited: "#e04a4a",
    tmz: "#b58cf0",
    rmz: "#4fc4d4",
    gliderSector: "#e6c200",
    reserved: "#4fd873",
    other: "#a0a0a0",
  };
  // What the map draws itself, for the light and the dark look.
  const OWN_COLORS = {
    light: {
      airspace: AIRSPACE_COLORS,
      fallback: "#e8e8e8",
      halo: "#fff",
      casing: "#fff",
      track: "#c2185b",
      saved: "#1a4fd6",
      alarm: "#d7191c",
      near: "#f28e1c",
      ring: "#000",
    },
    dark: {
      airspace: AIRSPACE_COLORS_DARK,
      fallback: "#000000",
      halo: "#000",
      casing: "#000",
      track: "#ff5ca8",
      saved: "#6f9bff",
      alarm: "#ff6b6b",
      near: "#ffb04d",
      ring: "#fff",
    },
  };
  // The layers of the relief, as in `RELIEF_LAYERS` of core-maps.
  const RELIEF_LAYERS = ["hillshade"];
  const themeColors = () => OWN_COLORS[look.dark ? "dark" : "light"];
  // An online style stays light in the dark look, so what lies on it keeps the light colours.
  const isBlackMap = () => look.dark && (usingFallback || typeof styleUrl === "object");
  const colors = () => OWN_COLORS[isBlackMap() ? "dark" : "light"];
  const airspaceColor = () => [
    "match",
    ["get", "category"],
    ...Object.entries(colors().airspace).flat(),
    colors().airspace.other,
  ];
  // These are filled lightly; all others only get a band along the inside of the border,
  // so that large airspaces do not cover the map.
  const FILLED_AIRSPACE = ["ctr", "restricted", "danger", "prohibited"];
  // Drawn with a dashed border: zones with rules (transponder, radio) and class E.
  const DASHED_AIRSPACE = ["tmz", "rmz", "classE"];
  const SOLID_AIRSPACE = FILLED_AIRSPACE.concat(["controlled", "gliderSector", "reserved", "other"]);
  // The airspace layers and the categories each one draws (null: all).
  const AIRSPACE_LAYERS = {
    "airspace-fill": FILLED_AIRSPACE,
    "airspace-band": null,
    "airspace-line": SOLID_AIRSPACE,
    "airspace-line-dashed": DASHED_AIRSPACE,
    "airspace-label": null,
  };

  let look = { dark: false, relief: false };
  let map = null;
  let marker = null;
  let styleUrl = null;
  let usingFallback = false;
  let follow = true;
  let coordinates = []; // [longitude, latitude] pairs of the track
  let savedCoordinates = []; // the same for a recorded flight being viewed
  let airspaceData = { type: "FeatureCollection", features: [] };
  let hiddenAirspace = ["other"]; // categories not shown
  let warned = []; // { index, level } of the airspaces that warn
  let position = null; // { longitude, latitude, course }
  let onFollowChange = () => {};
  let onMessage = () => {};
  let onTap = () => {};
  let tapMarker = null;
  let thermalUrl = null; // tile URL template of the thermal layer, null = off
  // Opacity of the thermal layer for the light and the dark map (0..1).
  let thermalOpacity = { light: 0.6, dark: 0.35 };
  // Thermal tiles that arrived as images, and those that failed; for the smoke test.
  const thermalTiles = { loaded: 0, failed: 0 };
  let landing = null; // { latitudeDeg, longitudeDeg, distanceM } or null
  let thermalPoints = []; // [{ latitudeDeg, longitudeDeg, meanClimbMps, ageS }] of this flight
  let hotspots = []; // kk7 points with a marker: [{ latitudeDeg, longitudeDeg, probability }]
  let chosenHotspot = null; // the point of the assist row: { latitudeDeg, longitudeDeg } or null
  let onMoveEnd = () => {};
  let formatDistance = (metres) => Math.round(metres) + " m";
  // The 3D replay of the saved flight: the core's modules once loaded, the open replay and
  // what the map was like before it (camera, whether two fingers could tilt).
  let replayModules = null;
  let replay = null;
  let beforeReplay = null;
  let styleLoads = 0; // for the smoke test: a style change while the replay is open
  let mapLoaded = false; // the map's first "load" has come, and with it the first fit
  // The saved flight's line on the ground while the replay is open: same colour, about 60 %
  // of its width, more transparent; the flown line in the air is the strong one.
  const QUIET_WIDTH = 0.6;
  const QUIET_OPACITY = 0.6;
  const LINE_WIDTH = { casing: 7, line: 4 };
  // Near-black sky and fog over the black map, matching `OWN_COLORS.dark`.
  const DARK_SKY = {
    "sky-color": "#000000",
    "horizon-color": "#141414",
    "fog-color": "#000000",
    "sky-horizon-blend": 0.6,
    "horizon-fog-blend": 0.6,
    "fog-ground-blend": 0.85,
  };

  /** Map symbols by name, drawn on a canvas; `null` for unknown names. */
  function drawSymbol(name) {
    const size = 32; // drawn at pixel ratio 2: 16 px on the map
    const canvas = document.createElement("canvas");
    canvas.width = size;
    canvas.height = size;
    const c = canvas.getContext("2d");
    c.lineJoin = "round";
    c.lineWidth = 3;
    c.strokeStyle = "#fff";
    if (name === "peak") {
      // Black triangle with a white edge.
      c.beginPath();
      c.moveTo(16, 4);
      c.lineTo(28, 26);
      c.lineTo(4, 26);
      c.closePath();
      c.stroke();
      c.fillStyle = "#2b2216";
      c.fill();
    } else if (name === "saddle") {
      // A small "pass" mark: two arcs facing each other, dark on a white edge.
      for (const color of ["#fff", "#3d3020"]) {
        c.strokeStyle = color;
        c.lineWidth = color === "#fff" ? 6 : 3;
        c.beginPath();
        c.arc(16, 2, 12, 0.35 * Math.PI, 0.65 * Math.PI);
        c.stroke();
        c.beginPath();
        c.arc(16, 30, 12, 1.35 * Math.PI, 1.65 * Math.PI);
        c.stroke();
      }
    } else if (name === "aerodrome") {
      // Blue circle with a runway bar.
      c.beginPath();
      c.arc(16, 16, 11, 0, 2 * Math.PI);
      c.fillStyle = "#1a3f8f";
      c.fill();
      c.stroke();
      c.fillStyle = "#fff";
      c.fillRect(7, 14, 18, 4);
    } else if (name === "fly-takeoff" || name === "fly-training") {
      // Takeoff: green triangle with a white edge (training hill: lighter green).
      c.beginPath();
      c.moveTo(16, 3);
      c.lineTo(29, 27);
      c.lineTo(3, 27);
      c.closePath();
      c.stroke();
      c.fillStyle = name === "fly-takeoff" ? "#1f8a24" : "#6cbf4f";
      c.fill();
    } else if (name === "fly-landing" || name === "fly-toplanding") {
      // Landing: yellow circle with "L" (top landing: "T").
      c.beginPath();
      c.arc(16, 16, 12, 0, 2 * Math.PI);
      c.fillStyle = "#f2c200";
      c.fill();
      c.strokeStyle = "#6b4e00";
      c.lineWidth = 2;
      c.stroke();
      c.fillStyle = "#3d2c00";
      c.font = "bold 17px sans-serif";
      c.textAlign = "center";
      c.textBaseline = "middle";
      c.fillText(name === "fly-landing" ? "L" : "T", 16, 17);
    } else if (name === "fly-site") {
      // Flying site of unknown kind: grey circle with a white edge.
      c.beginPath();
      c.arc(16, 16, 10, 0, 2 * Math.PI);
      c.stroke();
      c.fillStyle = "#6e6e6e";
      c.fill();
    } else if (name === "fly-obstacle") {
      // Aviation obstacle symbol: an inverted V with a dot at its foot, dark on a white edge.
      for (const color of ["#fff", "#1a1a1a"]) {
        c.strokeStyle = color;
        c.fillStyle = color;
        c.lineWidth = color === "#fff" ? 6 : 3;
        c.beginPath();
        c.moveTo(6, 28);
        c.lineTo(16, 4);
        c.lineTo(26, 28);
        c.stroke();
        c.beginPath();
        c.arc(16, 24, color === "#fff" ? 4.5 : 3, 0, 2 * Math.PI);
        c.fill();
      }
    } else if (name === "cross") {
      // Landing point: black X with a white edge.
      c.lineCap = "round";
      for (const color of ["#fff", "#000"]) {
        c.strokeStyle = color;
        c.lineWidth = color === "#fff" ? 8 : 4;
        c.beginPath();
        c.moveTo(7, 7);
        c.lineTo(25, 25);
        c.moveTo(25, 7);
        c.lineTo(7, 25);
        c.stroke();
      }
    } else {
      return null;
    }
    return c.getImageData(0, 0, size, size);
  }

  function markerElement() {
    const element = document.createElement("div");
    element.className = "position-marker";
    // A round dot, and in front of it a cone of 60° that shows the course over ground:
    // the marker is rotated to it. Without a course there is no cone.
    element.innerHTML =
      '<svg viewBox="0 0 60 60" width="60" height="60">' +
      '<path class="position-cone" d="M30 30 L13 0.6 A34 34 0 0 1 47 0.6 Z" style="fill:var(--ink)" fill-opacity="0.3"/>' +
      '<circle cx="30" cy="30" r="9" style="fill:var(--ink)"/>' +
      '<circle cx="30" cy="30" r="7" style="fill:var(--ink);stroke:var(--paper)" stroke-width="2.5"/>' +
      "</svg>";
    return element;
  }

  // Sources and layers belong to the style, so they must be added again after every
  // style change.
  function addOwnLayers() {
    // Airspaces first: the track goes on top of them.
    addAirspaceLayers();
    // Under labels and airspaces, so it needs the airspace layers to exist already.
    addThermalLayer();
    // The kk7 points lie above airspaces and thermal tiles, under the thermals of the flight.
    addHotspotLayers();
    // The thermals of the flight lie under the track and the landing cross.
    addFlightThermalLayers();
    addTrackLayers();
    // Above the track; the own position is an HTML marker and stays on top of all.
    addLandingLayer();
    applyRelief();
  }

  /** Adds the thermal source and layer, or only changes the tiles if they exist. */
  function addThermalLayer() {
    if (!thermalUrl) return;
    const existing = map.getSource(THERMAL_SOURCE);
    if (existing) {
      // Only a new URL reloads the tiles.
      if (existing.tiles?.[0] !== thermalUrl) existing.setTiles([thermalUrl]);
      return;
    }
    // Hidden while the replay is open (after a style change too), see `showThermalLayer`.
    map.addSource(THERMAL_SOURCE, {
      type: "raster",
      tiles: [thermalUrl],
      tileSize: 256,
      maxzoom: 10,
      attribution: KK7_ATTRIBUTION,
    });
    // Below the first label (symbol layer) of the style or the first layer of the app
    // itself (airspaces, track, landing), whichever comes first. Then labels, airspaces,
    // track and landing cross stay readable, also in a style without symbol layers.
    const ownIds = [SAVED_SOURCE, TRACK_SOURCE].flatMap((source) => [source + "-casing", source + "-line"]);
    ownIds.push(LANDING_SOURCE, FLIGHT_THERMALS, FLIGHT_THERMALS + "-label", HOTSPOTS, HOTSPOT_RING);
    const isOwn = (id) => id.startsWith("airspace-") || ownIds.includes(id);
    const first = map.getStyle().layers.find((layer) => layer.type === "symbol" || isOwn(layer.id));
    const beforeId = first ? first.id : undefined;
    map.addLayer({
      id: THERMAL_SOURCE,
      type: "raster",
      source: THERMAL_SOURCE,
      layout: { visibility: replay ? "none" : "visible" },
      paint: { "raster-opacity": currentThermalOpacity(), "raster-fade-duration": 0 },
    }, beforeId);
  }

  /**
   * Shows or hides the thermal layer. The replay hides it: its moving, tilted camera would
   * ask for the tiles of every new view, and a tile not stored yet would come from kk7.
   * A hidden layer asks for no tiles. While a style loads this does nothing: the new style's
   * layer takes the state of the replay in `addThermalLayer`.
   */
  function showThermalLayer(visible) {
    try {
      if (map && map.getLayer(THERMAL_SOURCE)) {
        map.setLayoutProperty(THERMAL_SOURCE, "visibility", visible ? "visible" : "none");
      }
    } catch (error) {
      console.warn("thermal visibility", error);
    }
  }

  function currentThermalOpacity() {
    return look.dark ? thermalOpacity.dark : thermalOpacity.light;
  }

  function applyThermalOpacity() {
    if (map && map.getLayer(THERMAL_SOURCE)) {
      map.setPaintProperty(THERMAL_SOURCE, "raster-opacity", currentThermalOpacity());
    }
  }

  function removeThermalLayer() {
    if (map.getLayer(THERMAL_SOURCE)) map.removeLayer(THERMAL_SOURCE);
    if (map.getSource(THERMAL_SOURCE)) map.removeSource(THERMAL_SOURCE);
  }

  function landingData() {
    return {
      type: "FeatureCollection",
      features: landing
        ? [{
          type: "Feature",
          properties: {},
          geometry: { type: "Point", coordinates: [landing.longitudeDeg, landing.latitudeDeg] },
        }]
        : [],
    };
  }

  // Points fade with their age: full strength when new, down to a quarter after 30 min.
  const thermalOpacityOf = (ageS) => Math.max(0.25, 1 - ageS / 1800);

  function flightThermalData() {
    return {
      type: "FeatureCollection",
      features: thermalPoints.map((point) => ({
        type: "Feature",
        properties: {
          label: SkyLogic.thermalLabel(point.meanClimbMps),
          opacity: thermalOpacityOf(point.ageS),
        },
        geometry: { type: "Point", coordinates: [point.longitudeDeg, point.latitudeDeg] },
      })),
    };
  }

  function addFlightThermalLayers() {
    if (map.getSource(FLIGHT_THERMALS)) return;
    map.addSource(FLIGHT_THERMALS, { type: "geojson", data: flightThermalData() });
    // Black with a white edge like the landing cross, so it reads on the light and the dark map.
    map.addLayer({
      id: FLIGHT_THERMALS,
      type: "circle",
      source: FLIGHT_THERMALS,
      paint: {
        "circle-radius": 9,
        "circle-color": "#000",
        "circle-stroke-color": "#fff",
        "circle-stroke-width": 2,
        "circle-opacity": ["get", "opacity"],
        "circle-stroke-opacity": ["get", "opacity"],
      },
    });
    // The number needs glyphs, which the fallback style does not have.
    if (!map.getStyle().glyphs) return;
    map.addLayer({
      id: FLIGHT_THERMALS + "-label",
      type: "symbol",
      source: FLIGHT_THERMALS,
      layout: {
        "text-field": ["get", "label"],
        "text-font": ["Noto Sans Regular"],
        "text-size": 11,
        "text-allow-overlap": true,
        "text-ignore-placement": true,
      },
      paint: {
        "text-color": "#fff",
        "text-halo-color": "#000",
        "text-halo-width": 1,
        "text-opacity": ["get", "opacity"],
      },
    });
  }

  function hotspotData() {
    const point = (p, properties) => ({
      type: "Feature",
      properties,
      geometry: { type: "Point", coordinates: [p.longitudeDeg, p.latitudeDeg] },
    });
    const features = hotspots.map((p) =>
      point(p, { chosen: false, opacity: SkyLogic.hotspotOpacity(p.probability) }));
    if (chosenHotspot) features.push(point(chosenHotspot, { chosen: true, opacity: 1 }));
    return { type: "FeatureCollection", features };
  }

  /**
   * Hides a layer without anything to draw: a hidden layer does not count its source as
   * used, so the kk7 attribution stands exactly while points are to be seen.
   */
  function showHotspotLayers() {
    if (!map) return;
    const visible = (layer, shown) => {
      if (map.getLayer(layer)) map.setLayoutProperty(layer, "visibility", shown ? "visible" : "none");
    };
    visible(HOTSPOTS, hotspots.length > 0);
    visible(HOTSPOT_RING, chosenHotspot !== null);
  }

  function addHotspotLayers() {
    if (map.getSource(HOTSPOTS)) return;
    map.addSource(HOTSPOTS, { type: "geojson", data: hotspotData(), attribution: KK7_ATTRIBUTION });
    // Small and white with a dark edge: clearly not a thermal of the flight (black, larger,
    // with a number). Stronger points are more opaque.
    map.addLayer({
      id: HOTSPOTS,
      type: "circle",
      source: HOTSPOTS,
      filter: ["!=", ["get", "chosen"], true],
      paint: {
        "circle-radius": 4,
        "circle-color": "#fff",
        "circle-stroke-color": "#1a1a1a",
        "circle-stroke-width": 1.5,
        "circle-opacity": ["get", "opacity"],
        "circle-stroke-opacity": ["get", "opacity"],
      },
    });
    // The point of the assist row: a ring, in the colour that reads on the map below.
    map.addLayer({
      id: HOTSPOT_RING,
      type: "circle",
      source: HOTSPOTS,
      filter: ["==", ["get", "chosen"], true],
      paint: {
        "circle-radius": 9,
        "circle-color": "rgba(0, 0, 0, 0)",
        "circle-stroke-color": colors().ring,
        "circle-stroke-width": 2.5,
      },
    });
    showHotspotLayers();
  }

  function addLandingLayer() {
    if (map.getSource(LANDING_SOURCE)) return;
    if (!map.hasImage("cross")) map.addImage("cross", drawSymbol("cross"), { pixelRatio: 2 });
    map.addSource(LANDING_SOURCE, { type: "geojson", data: landingData() });
    map.addLayer({
      id: LANDING_SOURCE,
      type: "symbol",
      source: LANDING_SOURCE,
      layout: {
        "icon-image": "cross",
        "icon-allow-overlap": true,
        "icon-ignore-placement": true,
      },
    });
  }

  /**
   * Shows the hint at the map edge while the landing point lies outside the visible map:
   * where the line from the map centre to the point crosses the edge (inset by
   * EDGE_INSET), kept clear of the boxes at the top. The arrow points along that same
   * line on the screen, so it still agrees with its place after panning; the distance is
   * the one from the pilot.
   */
  function updateLandingHint() {
    const hint = document.getElementById("landing-hint");
    if (!hint) return;
    const container = map && map.getContainer();
    if (!landing || replay || !container || container.clientWidth === 0) {
      hint.hidden = true;
      return;
    }
    const width = container.clientWidth;
    const height = container.clientHeight;
    const point = map.project([landing.longitudeDeg, landing.latitudeDeg]);
    const inside = point.x >= EDGE_INSET && point.x <= width - EDGE_INSET &&
      point.y >= EDGE_INSET && point.y <= height - EDGE_INSET;
    if (inside) {
      hint.hidden = true;
      return;
    }
    document.getElementById("landing-hint-distance").textContent = formatDistance(landing.distanceM);
    const cx = width / 2;
    const cy = height / 2;
    const dx = point.x - cx;
    const dy = point.y - cy;
    // Screen angle clockwise from "up" (screen y grows downwards, hence -dy).
    const toward = Math.atan2(dx, -dy) * 180 / Math.PI;
    document.getElementById("landing-hint-arrow").style.transform =
      `rotate(${toward.toFixed(1)}deg)`;
    hint.hidden = false;
    // Scale the vector from the centre down until it touches the inset rectangle.
    const scale = Math.min(
      dx === 0 ? Infinity : (cx - EDGE_INSET) / Math.abs(dx),
      dy === 0 ? Infinity : (cy - EDGE_INSET) / Math.abs(dy),
    );
    const edgeX = cx + dx * scale;
    const edgeY = cy + dy * scale;
    // Below all boxes at the top (readout, "Folgen", wind box), so that none is covered.
    const minTop = ["map-readout", "follow", "wind-box"]
      .map((id) => document.getElementById(id))
      .filter((element) => element && !element.hidden)
      .reduce((lowest, element) => Math.max(lowest, element.offsetTop + element.offsetHeight + 8), EDGE_INSET);
    // Above the scale and the attribution at the bottom.
    const maxTop = height - hint.offsetHeight - 36;
    const left = Math.min(Math.max(edgeX - hint.offsetWidth / 2, 10), width - hint.offsetWidth - 10);
    const top = Math.min(Math.max(edgeY - hint.offsetHeight / 2, minTop), Math.max(maxTop, minTop));
    hint.style.left = left.toFixed(0) + "px";
    hint.style.top = top.toFixed(0) + "px";
  }

  /** Shows or hides the relief of a dark offline style; the light one keeps its own. */
  function applyRelief() {
    if (!map || !look.dark) return;
    for (const layer of RELIEF_LAYERS) {
      if (map.getLayer(layer)) {
        map.setLayoutProperty(layer, "visibility", look.relief ? "visible" : "none");
      }
    }
  }

  /** Recolours what the map draws itself, for a style that stays (an online one). */
  function applyOwnColors() {
    if (!map || !map.getStyle()) return;
    const paint = (layer, property, value) => {
      if (map.getLayer(layer)) map.setPaintProperty(layer, property, value);
    };
    for (const layer of ["airspace-band", "airspace-line", "airspace-line-dashed"]) {
      paint(layer, "line-color", airspaceColor());
    }
    paint("airspace-fill", "fill-color", airspaceColor());
    paint("airspace-warning", "line-color", warningColor());
    paint("airspace-label", "text-color", airspaceColor());
    paint("airspace-label", "text-halo-color", colors().halo);
    paint(SAVED_SOURCE + "-casing", "line-color", colors().casing);
    paint(SAVED_SOURCE + "-line", "line-color", colors().saved);
    paint(TRACK_SOURCE + "-casing", "line-color", colors().casing);
    paint(TRACK_SOURCE + "-line", "line-color", colors().track);
    paint(HOTSPOT_RING, "circle-stroke-color", colors().ring);
    if (usingFallback) paint("background", "background-color", colors().fallback);
  }

  /** Filter expression for the visible airspaces drawn by a layer. */
  function airspaceFilter(layer) {
    const categories = AIRSPACE_LAYERS[layer];
    const visible = ["!", ["in", ["get", "category"], ["literal", hiddenAirspace]]];
    if (!categories) return visible;
    return ["all", visible, ["in", ["get", "category"], ["literal", categories]]];
  }

  function warningFilter() {
    return ["in", ["get", "index"], ["literal", warned.map((w) => w.index)]];
  }

  function warningColor() {
    const alarms = warned.filter((w) => w.level === "alarm").map((w) => w.index);
    return ["case", ["in", ["get", "index"], ["literal", alarms]], colors().alarm, colors().near];
  }

  function addAirspaceLayers() {
    if (map.getSource(AIRSPACE_SOURCE)) return;
    map.addSource(AIRSPACE_SOURCE, {
      type: "geojson",
      data: airspaceData,
      attribution: "Lufträume © openAIP (CC BY-NC 4.0)",
    });
    map.addLayer({
      id: "airspace-fill",
      type: "fill",
      source: AIRSPACE_SOURCE,
      filter: airspaceFilter("airspace-fill"),
      paint: { "fill-color": airspaceColor(), "fill-opacity": 0.1 },
    });
    // The rings come counterclockwise (Rust makes sure of it); on the screen, with y
    // pointing down, that is clockwise, so a positive offset lies inside.
    map.addLayer({
      id: "airspace-band",
      type: "line",
      source: AIRSPACE_SOURCE,
      filter: airspaceFilter("airspace-band"),
      layout: { "line-join": "round" },
      paint: {
        "line-color": airspaceColor(),
        "line-opacity": 0.25,
        "line-width": ["interpolate", ["linear"], ["zoom"], 7, 3, 12, 8],
        "line-offset": ["interpolate", ["linear"], ["zoom"], 7, 1.5, 12, 4],
      },
    });
    map.addLayer({
      id: "airspace-line",
      type: "line",
      source: AIRSPACE_SOURCE,
      filter: airspaceFilter("airspace-line"),
      layout: { "line-join": "round" },
      paint: { "line-color": airspaceColor(), "line-width": 1.4 },
    });
    map.addLayer({
      id: "airspace-line-dashed",
      type: "line",
      source: AIRSPACE_SOURCE,
      filter: airspaceFilter("airspace-line-dashed"),
      paint: { "line-color": airspaceColor(), "line-width": 1.4, "line-dasharray": [4, 2] },
    });
    // Airspaces that warn: a thick border, also for categories the map hides.
    map.addLayer({
      id: "airspace-warning",
      type: "line",
      source: AIRSPACE_SOURCE,
      filter: warningFilter(),
      layout: { "line-join": "round" },
      paint: { "line-color": warningColor(), "line-width": 5, "line-opacity": 0.85 },
    });
    // Labels need glyphs, which the fallback style does not have.
    if (!map.getStyle().glyphs) return;
    map.addLayer({
      id: "airspace-label",
      type: "symbol",
      source: AIRSPACE_SOURCE,
      minzoom: 9,
      filter: airspaceFilter("airspace-label"),
      layout: {
        "symbol-placement": "line",
        "symbol-spacing": 350,
        "text-field": ["get", "label"],
        "text-font": ["Noto Sans Regular"],
        "text-size": 11,
        "text-max-angle": 30,
        "text-keep-upright": true,
      },
      paint: {
        "text-color": airspaceColor(),
        "text-halo-color": colors().halo,
        "text-halo-width": 1.5,
      },
    });
  }

  function addTrackLayers() {
    if (map.getSource(TRACK_SOURCE)) return;
    // The recorded flight being viewed goes below the live track.
    addLine(SAVED_SOURCE, savedCoordinates, colors().saved);
    addLine(TRACK_SOURCE, coordinates, colors().track);
  }

  function addLine(source, points, color) {
    map.addSource(source, { type: "geojson", data: lineData(points) });
    // A casing in the colour of the ground sets the line apart from what lies below.
    map.addLayer({
      id: source + "-casing",
      type: "line",
      source,
      layout: { "line-join": "round", "line-cap": "round" },
      paint: { "line-color": colors().casing, ...linePaint(source, "casing") },
    });
    map.addLayer({
      id: source + "-line",
      type: "line",
      source,
      layout: { "line-join": "round", "line-cap": "round" },
      paint: { "line-color": color, ...linePaint(source, "line") },
    });
  }

  /** Width and opacity of a part of a line: the saved flight's is quiet while the replay is open. */
  function linePaint(source, part) {
    const quiet = replay !== null && source === SAVED_SOURCE;
    return {
      "line-width": LINE_WIDTH[part] * (quiet ? QUIET_WIDTH : 1),
      "line-opacity": quiet ? QUIET_OPACITY : 1,
    };
  }

  /** Draws the saved flight's line as `linePaint` says, in a style that already has it. */
  function applySavedLinePaint() {
    for (const part of ["casing", "line"]) {
      const layer = SAVED_SOURCE + "-" + part;
      if (!map.getLayer(layer)) continue;
      for (const [property, value] of Object.entries(linePaint(SAVED_SOURCE, part))) {
        map.setPaintProperty(layer, property, value);
      }
    }
  }

  function lineData(points) {
    return {
      type: "Feature",
      properties: {},
      geometry: { type: "LineString", coordinates: points },
    };
  }

  function refresh(source, points) {
    const mapSource = map && map.getSource(source);
    if (mapSource) mapSource.setData(lineData(points));
  }

  const refreshTrack = () => refresh(TRACK_SOURCE, coordinates);

  function fitSavedFlight() {
    if (!map || savedCoordinates.length === 0) return;
    const bounds = new maplibregl.LngLatBounds(savedCoordinates[0], savedCoordinates[0]);
    for (const point of savedCoordinates) bounds.extend(point);
    map.fitBounds(bounds, { padding: 70, maxZoom: 15, duration: 0 });
  }

  function setFollow(value) {
    follow = value;
    onFollowChange(follow);
    if (follow && position && map) {
      map.easeTo({ center: [position.longitude, position.latitude], duration: 300 });
    }
  }

  function create() {
    map = new maplibregl.Map({
      container: "map",
      style: styleUrl,
      center: position ? [position.longitude, position.latitude] : [11.0, 47.6],
      zoom: position ? 14 : 8,
      // The attribution must always be visible (terms of the tile providers).
      attributionControl: { compact: false },
      dragRotate: false,
      pitchWithRotate: false,
    });
    map.touchZoomRotate.disableRotation();
    map.addControl(new maplibregl.ScaleControl({ unit: "metric" }), "bottom-left");

    map.on("style.load", addOwnLayers);
    map.on("style.load", () => {
      styleLoads += 1;
    });
    // The offline styles use a few symbols that are drawn here instead of being
    // loaded from a sprite file.
    map.on("styleimagemissing", (event) => {
      const image = drawSymbol(event.id);
      if (image && !map.hasImage(event.id)) map.addImage(event.id, image, { pixelRatio: 2 });
    });
    // A flight chosen before the map existed: show it once the map has its size (not inside
    // a replay opened before that; closing it fits the flight then, see `closeReplay`).
    map.once("load", () => {
      mapLoaded = true;
      if (!replay) fitSavedFlight();
    });
    // Moving the map by hand stops following; the "Folgen" button turns it back on. The
    // replay's gestures leave the live map's "Folgen" as it was.
    map.on("dragstart", () => {
      if (!replay) setFollow(false);
    });
    map.on("move", updateLandingHint);
    // The page asks for the kk7 points of the view once the map stands still; the replay
    // moves the camera every frame and asks for nothing.
    map.on("moveend", () => {
      if (!replay) onMoveEnd();
    });
    // A tap (not a drag) asks for the airspaces at that place.
    map.on("click", (event) => {
      if (!replay) onTap(event.lngLat.lat, event.lngLat.lng);
    });
    map.on("data", (event) => {
      if (event.sourceId === THERMAL_SOURCE && event.dataType === "source" && event.tile) {
        thermalTiles.loaded += 1;
      }
    });
    map.on("error", (event) => {
      if (event.sourceId === THERMAL_SOURCE) thermalTiles.failed += 1;
      // If the style itself cannot be loaded there is no map at all: fall back once.
      if (!map.isStyleLoaded() && !usingFallback && !map.getSource(TRACK_SOURCE)) {
        usingFallback = true;
        map.setStyle(emptyStyle(), { diff: false });
        onMessage("Karte nicht ladbar (keine Verbindung?). Track und Position werden trotzdem gezeigt.");
      } else {
        console.warn("map error", event.error);
      }
    });

    marker = new maplibregl.Marker({ element: markerElement(), rotationAlignment: "map" });
    if (position) showPosition();
  }

  function showPosition() {
    // The live map's own position has no place in the replay; it comes back on closing.
    if (replay) return;
    marker.setLngLat([position.longitude, position.latitude]);
    const hasCourse = Number.isFinite(position.course);
    marker.setRotation(hasCourse ? position.course : 0);
    marker.getElement().querySelector(".position-cone").style.display = hasCourse ? "" : "none";
    marker.addTo(map);
    if (follow) map.jumpTo({ center: [position.longitude, position.latitude] });
  }

  return {
    configure(options) {
      onFollowChange = options.onFollowChange;
      onMessage = options.onMessage;
      onTap = options.onTap ?? (() => {});
      onMoveEnd = options.onMoveEnd ?? (() => {});
      formatDistance = options.formatDistance ?? formatDistance;
    },

    /** Marks the tapped place (or removes the mark with null). */
    markTap(latitude, longitude) {
      if (latitude === null) {
        tapMarker?.remove();
        return;
      }
      if (!tapMarker) {
        const element = document.createElement("div");
        element.className = "tap-marker";
        tapMarker = new maplibregl.Marker({ element });
      }
      tapMarker.setLngLat([longitude, latitude]).addTo(map);
    },

    airspaceColor: (category) => themeColors().airspace[category] ?? themeColors().airspace.other,

    /** Light or dark and the relief: `{ dark, relief }`. Changes nothing about the flight. */
    setLook(next) {
      look = { dark: next.dark, relief: next.relief };
      applyOwnColors();
      applyRelief();
      applyThermalOpacity();
    },

    /** What the map shows of the look; for the smoke test. */
    lookState() {
      const present = map ? RELIEF_LAYERS.filter((layer) => map.getLayer(layer)) : [];
      return {
        fallbackBackground: themeColors().fallback,
        relief: present.length
          ? present.some((layer) => map.getLayoutProperty(layer, "visibility") !== "none")
          : null,
        // Whether the contour lines show; `null` if the style has none.
        contours: map && map.getLayer("contour-major")
          ? map.getLayoutProperty("contour-major", "visibility") !== "none"
          : null,
        blackMap: isBlackMap(),
        trackColor: map && map.getLayer(TRACK_SOURCE + "-line")
          ? map.getPaintProperty(TRACK_SOURCE + "-line", "line-color")
          : null,
        ownLayers: Boolean(
          map && map.getLayer("airspace-line") && map.getLayer(TRACK_SOURCE + "-line"),
        ),
      };
    },

    /** Sets the style (URL or style object); reloads the map if it already exists. */
    setStyle(url) {
      styleUrl = url;
      usingFallback = false;
      onMessage("");
      // Without `diff: false` the map would only compare the two styles and remove the
      // layers it does not find in the new one, without the event that adds them again.
      if (map) map.setStyle(url, { diff: false });
    },

    /** Call when the map page becomes visible: WebGL needs a visible container. */
    show() {
      if (!map) {
        create();
      } else {
        map.resize();
        if (replay) return;
        if (savedCoordinates.length > 0 && !follow) fitSavedFlight();
        else if (follow && position) map.jumpTo({ center: [position.longitude, position.latitude] });
        updateLandingHint();
      }
    },

    /** For the self-test: whether the cone shows, and where the marker points. */
    markerState() {
      if (!marker || !position) return { cone: false, rotation: null };
      const cone = marker.getElement().querySelector(".position-cone");
      return { cone: cone.style.display !== "none", rotation: Math.round(marker.getRotation()) };
    },

    /** Latest position; `course` in degrees or null. */
    setPosition(latitude, longitude, course) {
      const first = position === null;
      position = { latitude, longitude, course };
      if (!map) return;
      if (first && follow) map.jumpTo({ center: [longitude, latitude], zoom: 14 });
      showPosition();
    },

    /** Appends points ({ latitudeDeg, longitudeDeg }) to the track. */
    addTrackPoints(points) {
      for (const point of points) coordinates.push([point.longitudeDeg, point.latitudeDeg]);
      refreshTrack();
    },

    clearTrack() {
      coordinates = [];
      refreshTrack();
    },

    /** Shows a recorded flight (points as from Rust) and zooms to it. */
    showSavedFlight(points) {
      savedCoordinates = points.map((point) => [point.longitudeDeg, point.latitudeDeg]);
      refresh(SAVED_SOURCE, savedCoordinates);
      // Otherwise the map would jump straight back to the own position.
      setFollow(false);
      fitSavedFlight();
    },

    hideSavedFlight() {
      savedCoordinates = [];
      refresh(SAVED_SOURCE, savedCoordinates);
    },

    /** Shows the airspaces (a GeoJSON feature collection). */
    setAirspaces(geojson) {
      airspaceData = geojson;
      const source = map && map.getSource(AIRSPACE_SOURCE);
      if (source) source.setData(airspaceData);
    },

    /** Hides the airspaces of these categories (names as in airspace.rs). */
    setAirspaceHidden(categories) {
      hiddenAirspace = categories;
      if (!map) return;
      for (const layer of Object.keys(AIRSPACE_LAYERS)) {
        if (map.getLayer(layer)) map.setFilter(layer, airspaceFilter(layer));
      }
    },

    /** Highlights the airspaces that warn: a list of { index, level }. */
    setWarnings(warnings) {
      const next = warnings.map((w) => ({ index: w.index, level: w.level }));
      if (JSON.stringify(next) === JSON.stringify(warned)) return;
      warned = next;
      if (!map || !map.getLayer("airspace-warning")) return;
      map.setFilter("airspace-warning", warningFilter());
      map.setPaintProperty("airspace-warning", "line-color", warningColor());
    },

    /** The landing point ({ latitudeDeg, longitudeDeg, distanceM }) or null. */
    setLanding(next) {
      const same = (landing === null && next === null) || (landing && next &&
        landing.latitudeDeg === next.latitudeDeg && landing.longitudeDeg === next.longitudeDeg &&
        landing.distanceM === next.distanceM);
      if (same) return;
      landing = next ? { ...next } : null;
      const source = map && map.getSource(LANDING_SOURCE);
      if (source) source.setData(landingData());
      updateLandingHint();
    },

    /** The thermals of the flight ([{ latitudeDeg, longitudeDeg, meanClimbMps, ageS }]); an empty list or null clears. */
    setThermals(points) {
      thermalPoints = points ? points.map((point) => ({ ...point })) : [];
      const source = map && map.getSource(FLIGHT_THERMALS);
      if (source) source.setData(flightThermalData());
    },

    thermalPointCount: () => thermalPoints.length,

    /**
     * The kk7 points with a marker ([{ latitudeDeg, longitudeDeg, probability }], empty
     * while the "Thermik" button is off) and the point of the assist row
     * ({ latitudeDeg, longitudeDeg } or null), which gets a ring in any case. Called with
     * every status: the map is only touched when something changed.
     */
    setHotspots(points, chosen) {
      const nextPoints = points ?? [];
      const nextChosen = chosen && Number.isFinite(chosen.latitudeDeg) && Number.isFinite(chosen.longitudeDeg)
        ? { latitudeDeg: chosen.latitudeDeg, longitudeDeg: chosen.longitudeDeg }
        : null;
      const sameChosen = (chosenHotspot === null && nextChosen === null) || (chosenHotspot && nextChosen &&
        chosenHotspot.latitudeDeg === nextChosen.latitudeDeg &&
        chosenHotspot.longitudeDeg === nextChosen.longitudeDeg);
      const samePoints = nextPoints === hotspots || (nextPoints.length === 0 && hotspots.length === 0);
      if (samePoints && sameChosen) return;
      hotspots = nextPoints;
      chosenHotspot = nextChosen;
      const source = map && map.getSource(HOTSPOTS);
      if (source) source.setData(hotspotData());
      showHotspotLayers();
    },

    /** How many kk7 markers the map has; for the smoke test. */
    hotspotCount: () => hotspots.length,

    /** Whether the ring of the point in the assist row is on the map; for the smoke test. */
    hotspotChosenShown: () => Boolean(chosenHotspot && map && map.getLayer(HOTSPOT_RING) &&
      map.getLayoutProperty(HOTSPOT_RING, "visibility") !== "none"),

    /** The visible part of the map for hotspots_in_view, or null before the map exists. */
    view() {
      if (!map) return null;
      const bounds = map.getBounds();
      return {
        south: bounds.getSouth(),
        west: bounds.getWest(),
        north: bounds.getNorth(),
        east: bounds.getEast(),
        zoom: map.getZoom(),
      };
    },

    /** Shows the thermal layer for this tile URL template; null removes layer and source. */
    setThermal(url) {
      thermalUrl = url;
      if (!map) return;
      try {
        if (url) addThermalLayer();
        else removeThermalLayer();
      } catch (error) {
        // The style is still loading; "style.load" calls addOwnLayers, which adds it.
        console.warn("thermal", error);
      }
    },

    thermalShown: () => Boolean(map && map.getSource(THERMAL_SOURCE)),

    /** Opacity of the thermal layer for the light and the dark map, each 0..1. */
    setThermalOpacity(light, dark) {
      thermalOpacity = { light, dark };
      applyThermalOpacity();
    },

    /** Thermal tiles loaded as images and failed so far; for the smoke test. */
    thermalTileCounts: () => ({ ...thermalTiles }),

    /** The opacity the thermal layer is drawn with, or null without the layer. */
    thermalOpacity: () =>
      map && map.getLayer(THERMAL_SOURCE) ? map.getPaintProperty(THERMAL_SOURCE, "raster-opacity") : null,

    /** Centre of the map, or null before the map exists. */
    center() {
      if (!map) return null;
      const centre = map.getCenter();
      return { latitude: centre.lat, longitude: centre.lng };
    },

    /** Loads the replay core once; resolves to `{ prepare, SPEEDS, DEFAULT_SPEED }`. */
    async loadReplay() {
      if (!replayModules) {
        const [core, view] = await Promise.all([
          import("./replay/replay-core.js"),
          import("./replay/replay-view.js"),
        ]);
        replayModules = { core, view };
      }
      const { prepare, SPEEDS, DEFAULT_SPEED } = replayModules.core;
      return { prepare, SPEEDS, DEFAULT_SPEED };
    },

    /**
     * Opens the 3D replay of a flight (what the core's `prepare` returned) and gives back
     * the `Replay`; throws without a map or before `loadReplay`. The own position hides
     * (the boxes of the live map hide with the class `replaying` of the page), rotation and
     * tilt by gesture are on, and the saved flight's line on the ground goes quiet.
     */
    openReplay(flight, onState) {
      if (!map || !replayModules) throw new Error("replay not ready");
      this.closeReplay();
      beforeReplay = {
        center: map.getCenter(),
        zoom: map.getZoom(),
        touchPitch: map.touchPitch.isEnabled(),
        // Before the first "load" the view is not the flight's yet: closing fits it.
        fit: !mapLoaded,
      };
      map.touchZoomRotate.enableRotation();
      map.dragRotate.enable();
      map.touchPitch.enable();
      marker.remove();
      document.getElementById("page-map").classList.add("replaying");
      showThermalLayer(false);
      // The look is taken now; a change of the look while open keeps this sky.
      const look = isBlackMap() ? { sky: DARK_SKY } : {};
      try {
        replay = new replayModules.view.Replay(map, maplibregl.MercatorCoordinate, flight, onState, undefined, look);
      } catch (error) {
        // Gives back what was changed above.
        replay = {};
        this.closeReplay();
        throw error;
      }
      applySavedLinePaint();
      updateLandingHint();
      return replay;
    },

    /**
     * Closes the replay and gives the map back: gestures, own position, the line as before,
     * the camera from before with pitch and bearing 0. Does nothing without a replay; safe
     * while a style loads (the new style draws the line as before by itself).
     */
    closeReplay() {
      if (!replay) return;
      const open = replay;
      replay = null;
      try {
        open.close?.();
      } finally {
        map.touchZoomRotate.disableRotation();
        map.dragRotate.disable();
        if (!beforeReplay.touchPitch) map.touchPitch.disable();
        document.getElementById("page-map").classList.remove("replaying");
        showThermalLayer(true);
        applySavedLinePaint();
        if (beforeReplay.fit && savedCoordinates.length > 0) {
          map.jumpTo({ bearing: 0, pitch: 0 });
          fitSavedFlight();
        } else {
          map.jumpTo({ center: beforeReplay.center, zoom: beforeReplay.zoom, bearing: 0, pitch: 0 });
        }
        beforeReplay = null;
        if (position) showPosition();
        updateLandingHint();
      }
    },

    replayOpen: () => replay !== null,

    /** What the smoke test checks of the replay on the map, or null before the map exists. */
    replayMapState() {
      if (!map) return null;
      const centre = map.getCenter();
      return {
        terrain: map.getTerrain() ?? null,
        layer: Boolean(map.getLayer("replay-flight")),
        pitch: map.getPitch(),
        bearing: map.getBearing(),
        center: { longitude: centre.lng, latitude: centre.lat },
        centreElevation: map.getCenterElevation(),
        // Whether the kk7 thermal layer is drawn (null without it).
        thermalVisible: map.getLayer(THERMAL_SOURCE)
          ? map.getLayoutProperty(THERMAL_SOURCE, "visibility") !== "none"
          : null,
        styleLoads,
      };
    },

    /**
     * Resolves to how often the map draws within `ms` after it next becomes idle: 0 while
     * a replay stands still. For the smoke test.
     */
    rendersAfterIdle(ms) {
      return new Promise((done) => {
        map.once("idle", () => {
          let renders = 0;
          const count = () => {
            renders += 1;
          };
          map.on("render", count);
          setTimeout(() => {
            map.off("render", count);
            done(renders);
          }, ms);
        });
        map.triggerRepaint();
      });
    },

    /**
     * Whether a gesture can turn the map; for the smoke test. MapLibre 5 has no getter for
     * the two-finger rotation, so its flag is read (private, checked against 5.24).
     */
    rotationEnabled: () => Boolean(map && (map.dragRotate.isEnabled() ||
      map.touchZoomRotate._rotationDisabled === false)),

    landingCount: () => (landing ? 1 : 0),
    trackLength: () => coordinates.length,
    warnedCount: () => warned.length,
    airspaceCount: () => airspaceData.features.length,
    toggleFollow: () => setFollow(!follow),
  };
})();
