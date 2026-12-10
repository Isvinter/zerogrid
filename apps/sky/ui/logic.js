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

  // ---- Statistics: the time boundaries of the periods and the texts of the page ----
  // Every boundary is a local midnight made with `new Date(y, m, d)`, never by adding
  // 86 400 s: a day with a change of summer time has 23 or 25 hours.

  const STATS_MONTHS = ["Jan", "Feb", "Mär", "Apr", "Mai", "Jun", "Jul", "Aug", "Sep", "Okt", "Nov", "Dez"];
  /** Calendar days of "weeks", today included. */
  const WEEKS_DAYS = 28;

  const dayOf = (date) => {
    const pad = (n, length) => String(n).padStart(length, "0");
    return `${pad(date.getFullYear(), 4)}-${pad(date.getMonth() + 1, 2)}-${pad(date.getDate(), 2)}`;
  };
  const span = (from, to) => ({ from_ms: from.getTime(), to_ms: to.getTime(), from_day: dayOf(from), to_day: dayOf(to) });
  /** Local midnight of the day `offset` days after the day of `now`. */
  const dayStart = (now, offset) => new Date(now.getFullYear(), now.getMonth(), now.getDate() + offset);
  /** Like `span`, both ends no later than `end`: a span beginning after it is empty. */
  function spanUntil(from, to, end) {
    const until = (date) => (date.getTime() > end.getTime() ? end : date);
    return span(until(from), until(to));
  }
  /** Tomorrow's midnight for the current year, else the end of the year. */
  const yearEnd = (year, now) => (year === now.getFullYear() ? dayStart(now, 1) : new Date(year + 1, 0, 1));
  const yearSpan = (year, end) => {
    const from = new Date(year, 0, 1);
    const to = new Date(year + 1, 0, 1);
    return end ? spanUntil(from, to, end) : span(from, to);
  };
  /** The years of "all": `firstYear` to the current one; only the current one if it is later or no number. */
  function statsYears(now, firstYear) {
    const current = now.getFullYear();
    const first = Number.isFinite(firstYear) && firstYear <= current ? Math.trunc(firstYear) : current;
    const out = [];
    for (let year = first; year <= current; year++) out.push(year);
    return out;
  }
  const weekDays = (now) => {
    const out = [];
    for (let i = 1 - WEEKS_DAYS; i <= 0; i++) out.push(dayStart(now, i));
    return out;
  };

  /** Period, previous period and bars for `choice` (`{ kind: "weeks" | "year" | "all", year? }`). */
  function statsQuery(choice, now, firstYear) {
    const metric = "time";
    if (choice.kind === "weeks") {
      const begin = dayStart(now, 1 - WEEKS_DAYS);
      return {
        period: span(begin, dayStart(now, 1)),
        previous: span(dayStart(now, 1 - 2 * WEEKS_DAYS), begin),
        bars: weekDays(now).map((day) => span(day, new Date(day.getFullYear(), day.getMonth(), day.getDate() + 1))),
        metric,
      };
    }
    if (choice.kind === "year") {
      // Months not begun yet keep their bar, empty.
      const year = choice.year;
      const end = yearEnd(year, now);
      const bars = [];
      for (let month = 0; month < 12; month++) {
        bars.push(spanUntil(new Date(year, month, 1), new Date(year, month + 1, 1), end));
      }
      return { period: yearSpan(year, end), previous: yearSpan(year - 1), bars, metric };
    }
    return {
      period: null,
      previous: null,
      bars: statsYears(now, firstYear).map((year) => yearSpan(year, yearEnd(year, now))),
      metric,
    };
  }

  /** One label per bar of `statsQuery`: day of the month, month, year. */
  function statsBarLabels(choice, now, firstYear) {
    if (choice.kind === "weeks") return weekDays(now).map((day) => String(day.getDate()));
    if (choice.kind === "year") return STATS_MONTHS.slice();
    return statsYears(now, firstYear).map(String);
  }

  /** Whether the year of `choice` can step by `by` (-1 back, +1 forward). */
  function statsCanStep(choice, by, now, firstYear) {
    if (choice.kind !== "year") return false;
    const target = choice.year + by;
    const years = statsYears(now, firstYear);
    return target >= years[0] && target <= now.getFullYear();
  }

  /** The local year of a time in milliseconds. */
  const statsYearOf = (ms) => new Date(ms).getFullYear();

  /** Heights 0..1 of the bars; all 0 when nothing is finite and positive. */
  function barHeights(values) {
    const usable = values.map((value) => (Number.isFinite(value) && value > 0 ? value : 0));
    const largest = usable.reduce((most, value) => Math.max(most, value), 0);
    return usable.map((value) => (largest > 0 ? value / largest : 0));
  }

  /** A whole number with a dot between the thousands. */
  const whole = (value) => String(Math.round(value)).replace(/\B(?=(\d{3})+(?!\d))/g, ".");
  /** "2:10" for a time in seconds, minutes rounded. */
  function hoursValue(seconds) {
    const minutes = Math.round(seconds / 60);
    return `${Math.floor(minutes / 60)}:${String(minutes % 60).padStart(2, "0")}`;
  }
  const hoursText = (seconds) => `${hoursValue(seconds)} h`;
  const kilometres = (metres) => `${comma(metres / 1000, 2)} km`;
  const metresText = (value) => `${whole(value)} m`;
  function climbText(value) {
    const text = comma(Math.abs(value), 1);
    if (text === "0,0") return "0,0 m/s";
    return `${value < 0 ? "−" : "+"}${text} m/s`;
  }

  /** The tiles flights, time, longest; the note shows the period before. */
  function statsTiles(stats, choice) {
    const { sums, previous } = stats;
    const longest = (s) => (s.longest_s === null || s.longest_s === undefined ? null : hoursValue(s.longest_s));
    const note = (value) => {
      if (!previous || choice.kind === "all") return [];
      return [choice.kind === "year" ? `${choice.year - 1}: ${value(previous)}` : `davor: ${value(previous)}`];
    };
    const time = (s) => (s.at_least ? `mind. ${hoursText(s.seconds)}` : hoursText(s.seconds));
    return [
      { id: "flights", label: "Flüge", value: whole(sums.flights), unit: "", notes: note((s) => whole(s.flights)) },
      {
        id: "time",
        label: "Flugzeit",
        value: sums.at_least ? `mind. ${hoursValue(sums.seconds)}` : hoursValue(sums.seconds),
        unit: "h",
        notes: note(time),
      },
      {
        id: "longest",
        label: "Längster Flug",
        value: longest(sums) ?? "–",
        unit: longest(sums) === null ? "" : "h",
        notes: note((s) => (longest(s) === null ? "–" : `${longest(s)} h`)),
      },
    ];
  }

  const statsBarValue = (bar, metric) => (metric === "flights" ? bar.flights : bar.seconds);
  const statsBarText = (label, bar, metric) =>
    `${label}: ${metric === "flights" ? whole(bar.flights) : hoursText(bar.seconds)}`;

  const RECORD_TITLES = {
    longest: "Längster Flug", path: "Längste Strecke", altitude: "Größte Höhe", climb: "Bestes Steigen", sink: "Stärkstes Sinken",
  };
  const RECORD_VALUES = {
    longest: hoursText, path: kilometres, altitude: metresText, climb: climbText, sink: climbText,
  };

  /** The rows of the records; `dateText(ms)` writes the day of a flight. */
  function statsRecordRows(stats, dateText) {
    return stats.records.map((record) => ({
      kind: record.kind,
      title: RECORD_TITLES[record.kind] ?? record.kind,
      value: (RECORD_VALUES[record.kind] ?? String)(record.value),
      name: dateText(record.start_ms),
      fileName: record.file_name,
    }));
  }

  const ladderText = (ladder, step) => `${whole(step)} ${ladder === "flights" ? "Flüge" : "Flugstunden"}`;

  /** Per ladder the step reached (with its date) and the next one, as text or null. */
  function statsMilestoneRows(stats, dateText) {
    return stats.milestones.map((m) => {
      let reached = null;
      if (m.reached !== null && m.reached !== undefined) {
        const what = ladderText(m.ladder, m.reached);
        reached = m.reached_at_ms === null || m.reached_at_ms === undefined
          ? `✓ ${what}`
          : `✓ ${what} · ${dateText(m.reached_at_ms)}`;
      }
      let next = null;
      if (m.next !== null && m.next !== undefined && m.remaining !== null && m.remaining !== undefined) {
        const rest = m.ladder === "flights" ? whole(m.remaining) : hoursText(m.remaining * 3600);
        next = `${ladderText(m.ladder, m.next)} – noch ${rest}`;
      }
      return { ladder: m.ladder, reached, next };
    });
  }

  /** True without a counted flight. */
  const statsEmpty = (stats) => stats.first_flight_ms === null || stats.first_flight_ms === undefined;

  return { bearingDeg, relativeDeg, distanceText, permissionShort, assistLine, rowValues, resetPage, sendView,
    STATS_MONTHS, statsQuery, statsBarLabels, statsCanStep, statsYearOf, barHeights, hoursText, statsTiles,
    statsBarValue, statsBarText, statsRecordRows, statsMilestoneRows, statsEmpty,
  };
})();

if (typeof module !== "undefined") module.exports = SkyLogic;
