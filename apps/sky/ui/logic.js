"use strict";
// What Sky shows, worked out from plain values: no DOM, no Tauri. The page uses it as
// the global `SkyLogic`; `node --test apps/sky/ui/tests/*.test.js` tests it without a browser.

const SkyLogic = (() => {
  const RAD = Math.PI / 180;
  const wrap = (degrees) => ((degrees % 360) + 360) % 360;
  const comma = (value, digits) => value.toFixed(digits).replace(".", ",");

  /** Initial course from one `{ latitude, longitude }` to another, 0–360. */
  function bearingDeg(from, to) {
    const lat1 = from.latitude * RAD;
    const lat2 = to.latitude * RAD;
    const dLon = (to.longitude - from.longitude) * RAD;
    const y = Math.sin(dLon) * Math.cos(lat2);
    const x = Math.cos(lat1) * Math.sin(lat2) - Math.sin(lat1) * Math.cos(lat2) * Math.cos(dLon);
    return wrap(Math.atan2(y, x) / RAD);
  }

  /** Where `bearing` lies as seen along `course`: 0 ahead, 90 to the right. */
  const relativeDeg = (bearing, course) => wrap(bearing - course);

  /** "850 m" below a kilometre (to 10 m), "1,2 km" from there. */
  function distanceText(metres) {
    const rounded = Math.round(metres / 10) * 10;
    return rounded < 1000 ? `${rounded} m` : `${comma(metres / 1000, 1)} km`;
  }

  /**
   * The most urgent problem with the permissions in a few words, or null. `hint` marks
   * one that only is a recommendation.
   */
  function permissionShort(permissions) {
    if (!permissions) return null;
    const p = permissions;
    const noLocation = p.location === "denied" || p.location === "restricted";
    const problems = [];
    if (noLocation) problems.push(["Kein Standortzugriff", false]);
    if (!noLocation && !p.preciseLocation) problems.push(["Genauer Standort ist aus", false]);
    if (p.motion === "denied" || p.motion === "restricted") {
      problems.push(["Bewegung & Fitness nicht erlaubt", false]);
    }
    if (p.location === "whenInUse") problems.push(["Standort nur beim Verwenden", true]);
    if (problems.length === 0) return null;
    const [text, hint] = problems[0];
    const more = problems.length > 1 ? ` (+${problems.length - 1})` : "";
    return { text: text + more, hint };
  }

  /**
   * The one line between the vario and the tiles: the most important of a missing
   * permission, an interrupted recording, a recommendation, the landing point, nothing.
   */
  function assistLine(state) {
    const { permission = null, interrupted = false, landing = null, fix = null } = state ?? {};
    const line = (kind, text, button = null, arrowDeg = null) => ({ kind, text, button, arrowDeg });
    const problem = permissionShort(permission);
    if (problem && !problem.hint) return line("permission", problem.text, "Einstellungen");
    if (interrupted) return line("interrupted", "Letzte Aufzeichnung wurde unerwartet beendet", "OK");
    if (problem) return line("hint", problem.text, "Einstellungen");
    if (landing && Number.isFinite(landing.distanceM)) {
      let arrow = null;
      if (fix && Number.isFinite(fix.courseDeg)) {
        const bearing = bearingDeg(
          { latitude: fix.latitudeDeg, longitude: fix.longitudeDeg },
          { latitude: landing.latitudeDeg, longitude: landing.longitudeDeg },
        );
        arrow = Math.round(relativeDeg(bearing, fix.courseDeg));
      }
      return line("landing", "Landepunkt " + distanceText(landing.distanceM), null, arrow);
    }
    return line("empty", "");
  }

  const SEASONS = {
    auto: "Automatisch", all: "Ganzes Jahr", jan: "Winter", apr: "Frühling", jul: "Sommer", oct: "Herbst",
  };
  const DAY_TIMES = {
    auto: "Automatisch", all: "Ganzer Tag", morning: "Morgens", midday: "Mittags", evening: "Abends",
  };
  // One decimal with a comma, a plus sign and a real minus sign.
  const signedComma = (value) => (value < 0 ? "−" : "+") + comma(Math.abs(value), 1);

  /** What the rows of the settings overview say under their titles; "" while unknown. */
  function rowValues(state) {
    const { settings, warning, mapStyle, mapLook, regions, thermal, airspaceFiles } = state ?? {};
    const values = { vario: "", warning: "", takeoff: "", maps: "", thermal: "", airspace: "" };
    if (settings) {
      values.vario =
        `Steigen ab ${signedComma(settings.climbThresholdMps)} · Sinken ab ${signedComma(settings.sinkThresholdMps)}`;
      values.takeoff = settings.toneAfterTakeoff ? "Ton erst ab Start" : "Ton sofort";
    }
    if (warning) {
      values.warning = warning.enabled
        ? `an · ${Math.round(warning.horizontalM)} m / ${Math.round(warning.verticalM)} m`
        : "aus";
    }
    if (mapStyle && mapLook && regions) {
      const installed = regions.filter((region) => region.installedVersion).length;
      const count = installed === 0 ? "keine Region" : installed === 1 ? "1 Region" : `${installed} Regionen`;
      values.maps = `${mapStyle === "topo" ? "Topo" : "Flugkarte"} · ${mapLook.dark ? "Dunkel" : "Hell"} · ${count}`;
    }
    if (thermal) {
      values.thermal = `${SEASONS[thermal.season] ?? thermal.season} · ${DAY_TIMES[thermal.dayTime] ?? thermal.dayTime}`;
    }
    if (airspaceFiles) {
      const total = airspaceFiles.reduce((sum, file) => sum + (file.airspaces ?? 0), 0);
      values.airspace =
        airspaceFiles.length === 0
          ? "Keine Daten"
          : `${airspaceFiles.length} ${airspaceFiles.length === 1 ? "Datei" : "Dateien"} · ${total} Lufträume`;
    }
    return values;
  }

  // The settings each page of the settings resets with "Standardwerte".
  const PAGE_FIELDS = {
    vario: ["climbThresholdMps", "sinkThresholdMps", "volume", "dampingS"],
    takeoff: ["toneAfterTakeoff", "takeoffSpeedKmh", "glideWindowS"],
  };

  /** A copy of `current` with only the values of `page` taken from `defaults`. */
  function resetPage(page, current, defaults) {
    const next = { ...current };
    for (const field of PAGE_FIELDS[page] ?? []) next[field] = defaults[field];
    return next;
  }

  // The states a direct send to Base leaves behind that still say something
  // about a flight the account synchronises.
  const SEND_STATES_KEPT = ["sent", "confirm_in_base", "deleted_in_base"];

  /**
   * What of the direct send to Base a flight shows. `syncState`: its mark of the
   * synchronisation, undefined without an account. A flight the account
   * synchronises reaches Base through the server: it is not "nicht gesendet", it
   * does not count for "Neue an Base senden", and the send is a side path. Sky
   * knows that the server has a flight, not whether Base fetched it.
   */
  function sendView(transfer, syncState) {
    const synced = syncState !== undefined && syncState !== "not_synced";
    return {
      showStatus: !synced || SEND_STATES_KEPT.includes(transfer.status),
      inBatch: Boolean(transfer.in_batch) && !synced,
      title: synced ? "Direkt an Base senden" : "An Base senden",
    };
  }

  return { bearingDeg, relativeDeg, distanceText, permissionShort, assistLine, rowValues, resetPage, sendView };
})();

if (typeof module !== "undefined") module.exports = SkyLogic;
