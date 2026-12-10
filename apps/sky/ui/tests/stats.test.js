process.env.TZ = "Europe/Berlin";
// Run with `node --test apps/sky/ui/tests/`.
const test = require("node:test");
const assert = require("node:assert/strict");
const L = require("../logic.js");

const MONTHS = ["Jan", "Feb", "Mär", "Apr", "Mai", "Jun", "Jul", "Aug", "Sep", "Okt", "Nov", "Dez"];
const HOUR_MS = 3_600_000;

function contiguous(bars) {
  for (let i = 1; i < bars.length; i++) assert.equal(bars[i].from_ms, bars[i - 1].to_ms);
}

test("weeks: 28 bars, last is today, previous 28 days before", () => {
  const q = L.statsQuery({ kind: "weeks" }, new Date(2026, 11, 10, 15), 2024);
  assert.equal(q.metric, "time");
  assert.equal(q.period.from_day, "2026-11-13");
  assert.equal(q.period.to_day, "2026-12-11");
  assert.equal(q.bars.length, 28);
  assert.equal(q.previous.from_day, "2026-10-16");
  assert.equal(q.previous.to_day, "2026-11-13");
  assert.equal(q.previous.to_ms, q.period.from_ms);
  contiguous(q.bars);
});

test("weeks across the end of summer time: gapless, the day of the change is 25 h", () => {
  const q = L.statsQuery({ kind: "weeks" }, new Date(2026, 10, 5, 12), 2024);
  contiguous(q.bars);
  assert.equal(q.bars[0].from_ms, q.period.from_ms);
  assert.equal(q.bars[27].to_ms, q.period.to_ms);
  const change = q.bars.find((b) => b.from_day === "2026-10-25");
  assert.equal(change.to_ms - change.from_ms, 25 * HOUR_MS);
});

test("weeks across the new year are gapless", () => {
  const q = L.statsQuery({ kind: "weeks" }, new Date(2027, 0, 5, 9), 2024);
  contiguous(q.bars);
  assert.equal(q.period.from_day, "2026-12-09");
  assert.equal(q.bars[27].to_day, "2027-01-06");
});

test("year: 12 bars, the current year ends tomorrow, previous is the whole last year", () => {
  const q = L.statsQuery({ kind: "year", year: 2026 }, new Date(2026, 11, 10, 15), 2024);
  assert.equal(q.period.from_day, "2026-01-01");
  assert.equal(q.period.to_day, "2026-12-11");
  assert.equal(q.bars.length, 12);
  assert.equal(q.previous.from_day, "2025-01-01");
  assert.equal(q.previous.to_day, "2026-01-01");
  contiguous(q.bars);
});

test("year: months not begun yet are empty", () => {
  const q = L.statsQuery({ kind: "year", year: 2026 }, new Date(2026, 2, 10), 2024);
  assert.equal(q.bars[3].from_ms, q.bars[3].to_ms);
  assert.equal(q.bars[2].to_day, "2026-03-11");
  assert.equal(q.period.to_day, "2026-03-11");
});

test("year: a past year is complete", () => {
  const q = L.statsQuery({ kind: "year", year: 2024 }, new Date(2026, 5, 1), 2024);
  assert.equal(q.bars[1].to_day, "2024-03-01");
  assert.equal(q.period.to_day, "2025-01-01");
});

test("all: no period, one bar per year", () => {
  const q = L.statsQuery({ kind: "all" }, new Date(2026, 11, 10), 2024);
  assert.equal(q.period, null);
  assert.equal(q.previous, null);
  assert.equal(q.bars.length, 3);
  assert.equal(q.bars[2].to_day, "2026-12-11");
  assert.equal(q.metric, "time");
  for (const first of [NaN, 2030]) {
    assert.equal(L.statsQuery({ kind: "all" }, new Date(2026, 11, 10), first).bars.length, 1);
  }
});

test("bar labels", () => {
  const now = new Date(2026, 11, 10);
  const weeks = L.statsBarLabels({ kind: "weeks" }, now, 2024);
  assert.equal(weeks[0], "13");
  assert.equal(weeks[27], "10");
  assert.deepEqual(L.statsBarLabels({ kind: "year", year: 2026 }, now, 2024), MONTHS);
  assert.deepEqual(L.STATS_MONTHS, MONTHS);
  assert.deepEqual(L.statsBarLabels({ kind: "all" }, now, 2024), ["2024", "2025", "2026"]);
});

test("statsCanStep and statsYearOf", () => {
  const now = new Date(2026, 11, 10);
  assert.equal(L.statsCanStep({ kind: "year", year: 2026 }, -1, now, 2024), true);
  assert.equal(L.statsCanStep({ kind: "year", year: 2026 }, 1, now, 2024), false);
  assert.equal(L.statsCanStep({ kind: "year", year: 2024 }, -1, now, 2024), false);
  assert.equal(L.statsCanStep({ kind: "year", year: 2024 }, 1, now, 2024), true);
  for (const by of [-1, 1]) {
    assert.equal(L.statsCanStep({ kind: "weeks" }, by, now, 2024), false);
    assert.equal(L.statsCanStep({ kind: "all" }, by, now, 2024), false);
  }
  assert.equal(L.statsYearOf(new Date(2025, 11, 31, 23, 30).getTime()), 2025);
});

test("barHeights", () => {
  assert.deepEqual(L.barHeights([0, 5, 10, NaN, -1]), [0, 0.5, 1, 0, 0]);
  assert.deepEqual(L.barHeights([0, 0]), [0, 0]);
});

test("hoursText", () => {
  assert.equal(L.hoursText(0), "0:00 h");
  assert.equal(L.hoursText(420), "0:07 h");
  assert.equal(L.hoursText(45000), "12:30 h");
  assert.equal(L.hoursText(3599), "1:00 h");
});

const sums = (flights, seconds, longest_s, at_least = false) => ({ flights, seconds, longest_s, at_least });

test("statsTiles: weeks, year, all", () => {
  const stats = { sums: sums(3, 7800, 4200), previous: sums(2, 3600, null) };
  const weeks = L.statsTiles(stats, { kind: "weeks" });
  assert.deepEqual(weeks.map((t) => t.id), ["flights", "time", "longest"]);
  assert.deepEqual(weeks[0], { id: "flights", label: "Flüge", value: "3", unit: "", notes: ["davor: 2"] });
  assert.deepEqual(weeks[1], { id: "time", label: "Flugzeit", value: "2:10", unit: "h", notes: ["davor: 1:00 h"] });
  assert.deepEqual(weeks[2], { id: "longest", label: "Längster Flug", value: "1:10", unit: "h", notes: ["davor: –"] });
  const year = L.statsTiles(stats, { kind: "year", year: 2026 });
  assert.deepEqual(year[0].notes, ["2025: 2"]);
  assert.deepEqual(year[1].notes, ["2025: 1:00 h"]);
  const all = L.statsTiles({ sums: sums(0, 0, null), previous: null }, { kind: "all" });
  assert.deepEqual(all[2], { id: "longest", label: "Längster Flug", value: "–", unit: "", notes: [] });
  assert.deepEqual(all[0].notes, []);
});

test("statsTiles: at least", () => {
  const tiles = L.statsTiles({ sums: sums(3, 7800, 4200, true), previous: null }, { kind: "weeks" });
  assert.equal(tiles[1].value, "mind. 2:10");
  assert.deepEqual(tiles[1].notes, []);
});

test("bar values and texts", () => {
  const bar = { seconds: 7800, flights: 3 };
  assert.equal(L.statsBarValue(bar, "seconds"), 7800);
  assert.equal(L.statsBarValue(bar, "flights"), 3);
  assert.equal(L.statsBarText("Mär", bar, "seconds"), "Mär: 2:10 h");
  assert.equal(L.statsBarText("Mär", bar, "flights"), "Mär: 3");
});

test("statsRecordRows", () => {
  const rec = (kind, value) => ({ kind, value, file_name: `${kind}.igc`, start_ms: 5 });
  const rows = L.statsRecordRows(
    {
      records: [rec("longest", 45000), rec("path", 12340), rec("altitude", 2345), rec("climb", 3.2), rec("sink", -2.8)],
    },
    (ms) => `day${ms}`,
  );
  assert.deepEqual(
    rows.map((r) => [r.kind, r.title, r.value, r.name, r.fileName]),
    [
      ["longest", "Längster Flug", "12:30 h", "day5", "longest.igc"],
      ["path", "Längste Strecke", "12,34 km", "day5", "path.igc"],
      ["altitude", "Größte Höhe", "2.345 m", "day5", "altitude.igc"],
      ["climb", "Bestes Steigen", "+3,2 m/s", "day5", "climb.igc"],
      ["sink", "Stärkstes Sinken", "−2,8 m/s", "day5", "sink.igc"],
    ],
  );
  const zero = L.statsRecordRows({ records: [rec("climb", 0), rec("sink", -0.01)] }, () => "");
  assert.deepEqual(zero.map((r) => r.value), ["0,0 m/s", "0,0 m/s"]);
});

test("statsMilestoneRows", () => {
  const date = (ms) => `d${ms}`;
  const rows = L.statsMilestoneRows(
    {
      milestones: [
        { ladder: "flights", current: 12, reached: 10, reached_at_ms: 7, next: 25, remaining: 13 },
        { ladder: "flight_hours", current: 1, reached: 1, reached_at_ms: null, next: 5, remaining: 3.5 },
        { ladder: "flights", current: 3, reached: null, reached_at_ms: null, next: 10, remaining: 7 },
        { ladder: "flight_hours", current: 9999, reached: 1000, reached_at_ms: 9, next: null, remaining: null },
      ],
    },
    date,
  );
  assert.deepEqual(rows[0], { ladder: "flights", reached: "✓ 10 Flüge · d7", next: "25 Flüge – noch 13" });
  assert.equal(rows[1].reached, "✓ 1 Flugstunden");
  assert.ok(rows[1].next.includes("noch 3:30 h"));
  assert.deepEqual(rows[2], { ladder: "flights", reached: null, next: "10 Flüge – noch 7" });
  assert.deepEqual(rows[3], { ladder: "flight_hours", reached: "✓ 1.000 Flugstunden · d9", next: null });
});

test("statsEmpty", () => {
  assert.equal(L.statsEmpty({ first_flight_ms: null }), true);
  assert.equal(L.statsEmpty({ first_flight_ms: 5 }), false);
});
