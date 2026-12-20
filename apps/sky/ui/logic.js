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

  // One decimal with a comma, a plus sign and a real minus sign.
  const signedComma = (value) => (value < 0 ? "−" : "+") + comma(Math.abs(value), 1);

  /** The label of a thermal point on the map, for example "+1,8". */
  const thermalLabel = (meanClimbMps) => signedComma(meanClimbMps);

  /**
   * A key of the thermal points that only changes when something visible does: the count
   * and per point the position to about 10 m (4 decimals of a degree), the climb to one
   * decimal and the age to 10 s. The points move a little with every status while there
   * is wind; the map is only set again when this key changes. A missing number never
   * throws (that would stop the whole status from being shown); it becomes "–".
   */
  function thermalPointsKey(points) {
    if (!points || points.length === 0) return "0";
    const fixed = (value, digits) => (Number.isFinite(value) ? value.toFixed(digits) : "–");
    const parts = points.map((p) =>
      [
        fixed(p?.latitudeDeg, 4),
        fixed(p?.longitudeDeg, 4),
        fixed(p?.meanClimbMps, 1),
        Number.isFinite(p?.ageS) ? Math.round(p.ageS / 10) : "–",
      ].join(","));
    return `${points.length}|${parts.join(";")}`;
  }

  /**
   * A key that changes when Sky notes a new thermal, for keeping the pilot's pick in the
   * assist row (`keepAssistPick`): the count and the mean climb of each thermal, newest
   * first, to one decimal. Not their positions: the wind moves every remembered thermal
   * with each status, which would drop the pick every few seconds. A new thermal raises
   * the count or, with the memory full, shifts the climbs by one. Not the age either (it
   * grows all the time). A missing number never throws; it becomes "–".
   */
  function notedThermalsKey(points) {
    if (!points || points.length === 0) return "0";
    const climbs = points.map((p) => (Number.isFinite(p?.meanClimbMps) ? p.meanClimbMps.toFixed(1) : "–"));
    return `${points.length}|${climbs.join(";")}`;
  }

  // The markers of the kk7 thermal points: the weakest point shown (probability 0.15, the
  // lower limit of the candidates) gets WEAK_OPACITY, and from STRONG_PROBABILITY on they
  // are fully opaque; linear in between. Faint points stay visible, strong ones stand out.
  const WEAK_PROBABILITY = 0.15;
  const STRONG_PROBABILITY = 0.4;
  const WEAK_OPACITY = 0.45;

  /** Opacity (0.45–1) of a thermal point's marker by its probability; 0.45 for a missing one. */
  function hotspotOpacity(probability) {
    if (!Number.isFinite(probability)) return WEAK_OPACITY;
    const share = Math.min(1, Math.max(0, (probability - WEAK_PROBABILITY) / (STRONG_PROBABILITY - WEAK_PROBABILITY)));
    return WEAK_OPACITY + share * (1 - WEAK_OPACITY);
  }

  /**
   * The stock line on the page "Thermikassistent": "412 Punkte · Umgebung zuletzt heute
   * 9:40", on another day with the date as in the statistics ("17.12.2026"); without a
   * fetch around a position only the count. `info` as from `hotspots_info`, `now` a Date.
   */
  function hotspotInfoText(info, now) {
    const points = info?.points ?? 0;
    if (!(points > 0)) return "Noch keine Punkte. Braucht Netz am Boden, bei laufendem Vario.";
    const count = points === 1 ? "1 Punkt" : `${points} Punkte`;
    const fetched = info.positionFetchedUnixS;
    if (!Number.isFinite(fetched)) return count;
    const at = new Date(fetched * 1000);
    const pad = (n) => String(n).padStart(2, "0");
    const sameDay = at.getFullYear() === now.getFullYear() && at.getMonth() === now.getMonth() &&
      at.getDate() === now.getDate();
    const when = sameDay
      ? `heute ${at.getHours()}:${pad(at.getMinutes())}`
      : `${pad(at.getDate())}.${pad(at.getMonth() + 1)}.${at.getFullYear()}`;
    return `${count} · Umgebung zuletzt ${when}`;
  }

  // How often the page asks Rust to hand the thermal points to the engine and maybe fetch
  // around the position, while there is a fix (ms). Rust itself asks kk7 only standing
  // still on the ground and limits the requests; this only keeps the calls few.
  const HOTSPOT_TICK_MS = 10000;

  /**
   * The place for `hotspots_tick`: the fix of the status, on the ground and in the air, or
   * null without a usable one. Not tied to `groundStill`: the stored points must reach the
   * engine also when it took off soon after "Start" or was started in the air (the engine
   * takes a list in flight until the flight has a layer). Requests stay on the ground:
   * Rust checks that itself.
   */
  function hotspotTickPlace(status) {
    const fix = status?.fix;
    if (!Number.isFinite(fix?.latitudeDeg) || !Number.isFinite(fix?.longitudeDeg)) return null;
    return { latitude: fix.latitudeDeg, longitude: fix.longitudeDeg };
  }

  /**
   * Whether the page calls `hotspots_tick` now: at once when a status first has a place,
   * then every 10 s while it has one. Without a place: no call, and the timer starts over.
   * Returns the time of the last call to keep (null: none yet).
   */
  function hotspotTickStep(lastTickMs, hasPlace, nowMs) {
    if (!hasPlace) return { tick: false, lastTickMs: null };
    const due = lastTickMs === null || nowMs - lastTickMs >= HOTSPOT_TICK_MS || nowMs < lastTickMs;
    return due ? { tick: true, lastTickMs: nowMs } : { tick: false, lastTickMs };
  }

  /** A shift with finite numbers that goes somewhere: (0, 0) has no direction. */
  const realShift = (east, north) => Number.isFinite(east) && Number.isFinite(north) && (east !== 0 || north !== 0);

  /** The bearing from the glider's fix to a point, as seen along its course; null without a course. */
  function arrowToward(fix, latitudeDeg, longitudeDeg) {
    if (!fix || !Number.isFinite(fix.courseDeg)) return null;
    const bearing = bearingDeg(
      { latitude: fix.latitudeDeg, longitude: fix.longitudeDeg },
      { latitude: latitudeDeg, longitude: longitudeDeg },
    );
    return Math.round(relativeDeg(bearing, fix.courseDeg));
  }

  /** The centring help while circling, or null. It owns the row: nothing else shows, nothing cycles. */
  function circlingLine(thermal, line) {
    const view = thermal?.view;
    if (!view?.circling) return null;
    if (view.advice === "shift") {
      const east = view.shiftEastM;
      const north = view.shiftNorthM;
      let arrow = null;
      if (realShift(east, north) && Number.isFinite(view.headingDeg)) {
        // atan2(east, north) is the compass direction of the shift.
        arrow = Math.round(relativeDeg(wrap(Math.atan2(east, north) / RAD), view.headingDeg));
      }
      return line("thermal", "Verlagern", null, arrow);
    }
    if (view.advice === "centred") {
      const mean = Number.isFinite(view.meanClimbMps) ? ` · Ø ${signedComma(view.meanClimbMps)}` : "";
      return line("thermal", "Zentriert" + mean);
    }
    return line("thermal", "");
  }

  /** True for a point with finite coordinates and distance (the way back, the next thermal, the landing point). */
  const usablePoint = (p) =>
    !!p && Number.isFinite(p.distanceM) && Number.isFinite(p.latitudeDeg) && Number.isFinite(p.longitudeDeg);

  /** The three lines the pilot can cycle through, in this order. */
  const ASSIST_ORDER = ["back", "next", "landing"];

  /** Which of the cycling lines have something to show now. */
  function availableKinds(state) {
    const { landing = null, thermal = null } = state ?? {};
    const have = {
      // The way back only needs a distance (as before); its arrow also needs coordinates.
      back: !!thermal?.back && Number.isFinite(thermal.back.distanceM),
      next: usablePoint(thermal?.next),
      landing: !!landing && Number.isFinite(landing.distanceM),
    };
    return ASSIST_ORDER.filter((kind) => have[kind]);
  }

  /** True when the row shows a permission problem, an interruption, a hint or the centring help. */
  function rowIsTaken(state) {
    const { permission = null, interrupted = false, thermal = null } = state ?? {};
    return !!permissionShort(permission) || interrupted || !!thermal?.view?.circling;
  }

  /**
   * The lines the tap cycles through right now, in order "back", "next", "landing".
   * Empty while something more important owns the row.
   */
  function assistKinds(state) {
    return rowIsTaken(state) ? [] : availableKinds(state);
  }

  /** The line after `shown`, wrapping round; null with fewer than two lines (no cycle). */
  function nextAssistPick(kinds, shown) {
    if (!kinds || kinds.length < 2) return null;
    const at = kinds.indexOf(shown);
    return kinds[(at + 1) % kinds.length];
  }

  /**
   * Keeps the pilot's pick only while its line exists and no new thermal was noted
   * since (`thermalsKey` now against `pickedAtKey` at the time of the tap).
   */
  function keepAssistPick(pick, kinds, thermalsKey, pickedAtKey) {
    if (!pick || !kinds || !kinds.includes(pick)) return null;
    return thermalsKey === pickedAtKey ? pick : null;
  }

  /**
   * The one line between the vario and the tiles: the most important of a missing
   * permission, an interrupted recording, a recommendation, the centring help, then
   * the way back, the next thermal point or the landing point (`pick` chooses among
   * these; without it or without that line the first one), nothing. `cycle` says that
   * more than one of the three is available, so a tap can change the line.
   */
  function assistLine(state) {
    const { permission = null, interrupted = false, landing = null, fix = null, thermal = null, pick = null } =
      state ?? {};
    const line = (kind, text, button = null, arrowDeg = null, cycle = false) => ({
      kind, text, button, arrowDeg, cycle,
    });
    const problem = permissionShort(permission);
    if (problem && !problem.hint) return line("permission", problem.text, "Einstellungen");
    if (interrupted) return line("interrupted", "Letzte Aufzeichnung wurde unerwartet beendet", "OK");
    if (problem) return line("hint", problem.text, "Einstellungen");
    const circling = circlingLine(thermal, line);
    if (circling) return circling;
    const kinds = availableKinds(state);
    const cycle = kinds.length > 1;
    const shown = kinds.includes(pick) ? pick : kinds[0];
    if (shown === "back") {
      const back = thermal.back;
      const climb = Number.isFinite(back.meanClimbMps) ? ` ${signedComma(back.meanClimbMps)}` : "";
      const text = `Bart${climb} · ${distanceText(back.distanceM)}`;
      return line("back", text, null, arrowToward(fix, back.latitudeDeg, back.longitudeDeg), cycle);
    }
    if (shown === "next") {
      const next = thermal.next;
      const arrow = arrowToward(fix, next.latitudeDeg, next.longitudeDeg);
      return line("next", "Thermik " + distanceText(next.distanceM), null, arrow, cycle);
    }
    if (shown === "landing") {
      const arrow = arrowToward(fix, landing.latitudeDeg, landing.longitudeDeg);
      return line("landing", "Landepunkt " + distanceText(landing.distanceM), null, arrow, cycle);
    }
    return line("empty", "");
  }

  const clamp = (value, low, high) => Math.min(high, Math.max(low, value));

  /**
   * The circle picture in pixels of a square `size`: the centre of the circle in the
   * middle, turned so that the heading points up. `shownRadiusM` (the smoothed radius)
   * sets the scale; 9 % of the size stay free at the edge. No NaN, whatever comes in.
   */
  function circlePicture(view, size, shownRadiusM) {
    const picture = { dots: [], arrow: null, own: null };
    if (!view || !Number.isFinite(size) || size <= 0 || !Number.isFinite(shownRadiusM)) return picture;
    const middle = size / 2;
    const heading = (Number.isFinite(view.headingDeg) ? view.headingDeg : 0) * RAD;
    const scale = (middle - 0.09 * size) / Math.max(shownRadiusM, 10);
    // East/north metres from the centre to pixels: "forward" is along the heading.
    const place = (east, north) => {
      const forward = east * Math.sin(heading) + north * Math.cos(heading);
      const right = east * Math.cos(heading) - north * Math.sin(heading);
      return { x: middle + right * scale, y: middle - forward * scale };
    };
    const ownEast = view.ownEastM;
    const ownNorth = view.ownNorthM;
    if (Number.isFinite(ownEast) && Number.isFinite(ownNorth)) {
      const own = place(ownEast, ownNorth);
      if (own.x >= 0 && own.x <= size && own.y >= 0 && own.y <= size) picture.own = own;
    }
    if (shownRadiusM <= 0 || (Number.isFinite(view.radiusM) && view.radiusM <= 0)) return picture;
    for (const dot of view.dots ?? []) {
      if (!Number.isFinite(dot.eastM) || !Number.isFinite(dot.northM)) continue;
      const climb = Number.isFinite(dot.climbRateMps) ? dot.climbRateMps : 0;
      const spot = place(dot.eastM, dot.northM);
      const hollow = climb <= 0;
      const r = hollow ? size * 0.015 : size * (0.015 + 0.0125 * clamp(climb, 0, 4));
      picture.dots.push({ x: spot.x, y: spot.y, r, hollow });
    }
    if (view.advice === "shift" && realShift(view.shiftEastM, view.shiftNorthM)) {
      const end = place(view.shiftEastM, view.shiftNorthM);
      picture.arrow = { x1: middle, y1: middle, x2: end.x, y2: end.y };
    }
    return picture;
  }

  /** The radius shown: the first value as it is, then a tenth of the way to each new one. */
  const smoothRadius = (previous, next) =>
    previous === null || previous === undefined ? next : previous + 0.1 * (next - previous);

  const SEASONS = {
    auto: "Automatisch", all: "Ganzes Jahr", jan: "Winter", apr: "Frühling", jul: "Sommer", oct: "Herbst",
  };
  const DAY_TIMES = {
    auto: "Automatisch", all: "Ganzer Tag", morning: "Morgens", midday: "Mittags", evening: "Abends",
  };

  /** What the rows of the settings overview say under their titles; "" while unknown. */
  function rowValues(state) {
    const { settings, warning, mapStyle, mapLook, regions, thermal, airspaceFiles } = state ?? {};
    const values = { vario: "", warning: "", takeoff: "", maps: "", thermal: "", airspace: "", assistant: "" };
    if (settings) {
      values.assistant = settings.assistantEnabled ? "Ein" : "Aus";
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
    assistant: ["assistantEnabled", "circleViewHoldS", "thermalReturnMin", "hotspotsEnabled", "hotspotReserveM"],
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

  // ---- 3D replay of a saved flight ----

  /**
   * A saved flight as `flight_replay` gives it, in the shape the replay core's `prepare`
   * takes: `{ points: [{ t, lon, lat, ele, ground }], ends }`. The points run from takeoff
   * to landing, so the ends are the times of the first and the last point.
   */
  function replayPoints(flight) {
    const points = flight.points.map((p) => ({
      t: p.timeMs,
      lon: p.longitudeDeg,
      lat: p.latitudeDeg,
      ele: p.altitudeM ?? null,
      ground: p.groundM ?? null,
    }));
    const first = points[0];
    const last = points[points.length - 1];
    return {
      points,
      ends: {
        startMs: first ? first.t : NaN,
        endMs: last ? last.t : NaN,
        startGrounded: Boolean(flight.startGrounded),
        endGrounded: Boolean(flight.endGrounded),
      },
    };
  }

  /**
   * Why the replay cannot open, or null: `running` while the vario runs (whatever the
   * flight), `no_points` without two points with an altitude, `no_terrain` if no point
   * has ground below it.
   */
  function replayRefusal(flight, running) {
    if (running) return "running";
    const points = flight?.points ?? [];
    if (points.length < 2 || points.every((p) => p.altitudeM === null || p.altitudeM === undefined)) {
      return "no_points";
    }
    if (points.every((p) => p.groundM === null || p.groundM === undefined)) return "no_terrain";
    return null;
  }

  /**
   * The values of the moment in one line, such as
   * "11:01:39 · 1.119 m · ca. 406 m ü. G. · −1,6 m/s · 32 km/h": local time of the phone,
   * recorded altitude, height above ground („ca.“ when the core aligned the flight to the
   * terrain, a dash without ground), climb and speed.
   */
  function replayValues(state) {
    const { moment, aligned } = state;
    const date = new Date(moment.t);
    const time = [date.getHours(), date.getMinutes(), date.getSeconds()]
      .map((part) => String(part).padStart(2, "0")).join(":");
    const agl = moment.agl === null || moment.agl === undefined
      ? "– ü. G."
      : `${aligned ? "ca. " : ""}${whole(moment.agl)} m ü. G.`;
    // No sign before a rounded 0, as Base does it.
    const size = comma(Math.abs(moment.climb), 1);
    const sign = size === comma(0, 1) ? "" : moment.climb > 0 ? "+" : "−";
    return [
      time,
      `${whole(moment.ele)} m`,
      agl,
      `${sign}${size} m/s`,
      `${whole(moment.speedMps * 3.6)} km/h`,
    ].join(" · ");
  }

  return { thermalLabel, thermalPointsKey, notedThermalsKey, hotspotOpacity, hotspotInfoText, hotspotTickPlace, hotspotTickStep, bearingDeg, relativeDeg, distanceText, permissionShort, assistLine, assistKinds, nextAssistPick, keepAssistPick, circlePicture, smoothRadius, rowValues, resetPage, sendView,
    STATS_MONTHS, statsQuery, statsBarLabels, statsCanStep, statsYearOf, barHeights, hoursText, statsTiles,
    statsBarValue, statsBarText, statsRecordRows, statsMilestoneRows, statsEmpty,
    replayPoints, replayRefusal, replayValues,
  };
})();

if (typeof module !== "undefined") module.exports = SkyLogic;
