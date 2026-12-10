process.env.TZ = "Europe/Berlin";

import test from "node:test";
import assert from "node:assert/strict";

const { barLabels, queryFor } = await import("../src/stats-periods.ts");

const MONTHS = ["Jan", "Feb", "Mär", "Apr", "Mai", "Jun", "Jul", "Aug", "Sep", "Okt", "Nov", "Dez"];
const DAY_MS = 86_400_000;

/** Whether `ms` is a local midnight. */
function isMidnight(ms) {
  const d = new Date(ms);
  return d.getHours() === 0 && d.getMinutes() === 0 && d.getSeconds() === 0 && d.getMilliseconds() === 0;
}

test("weeks: 28 bars, the last one is today", () => {
  const now = new Date(2026, 11, 10, 15, 30);
  const query = queryFor({ kind: "weeks" }, "distance", now, 2020);
  assert.equal(query.metric, "distance");
  assert.equal(query.bars.length, 28);
  const last = query.bars[27];
  assert.equal(last.from_day, "2026-12-10");
  assert.equal(last.to_day, "2026-12-11");
  assert.equal(last.from_ms, new Date(2026, 11, 10).getTime());
  assert.equal(query.bars[0].from_day, "2026-11-13");
  assert.equal(query.period.from_day, "2026-11-13");
  assert.equal(query.period.to_day, "2026-12-11");
  assert.equal(query.period.to_ms, new Date(2026, 11, 11).getTime());
  // The previous period ends where the period begins and is 28 days long.
  assert.equal(query.previous.to_ms, query.period.from_ms);
  assert.equal(query.previous.to_day, "2026-11-13");
  assert.equal(query.previous.from_day, "2026-10-16");
  // The bars follow each other without a gap.
  for (let i = 1; i < 28; i++) assert.equal(query.bars[i].from_ms, query.bars[i - 1].to_ms);
  assert.equal(query.bars[0].from_ms, query.period.from_ms);
  assert.equal(last.to_ms, query.period.to_ms);
});

test("weeks across the end of summer time are 28 calendar days", () => {
  // Summer time ended on 2026-10-25 in Berlin.
  const now = new Date(2026, 10, 10, 8, 0);
  const query = queryFor({ kind: "weeks" }, "time", now, 2020);
  for (const bar of query.bars) {
    assert.ok(isMidnight(bar.from_ms), `${bar.from_day} begins at local midnight`);
    assert.ok(isMidnight(bar.to_ms), `${bar.to_day} ends at local midnight`);
  }
  assert.equal(query.period.from_day, "2026-10-14");
  assert.equal(query.period.to_day, "2026-11-11");
  assert.equal(query.period.to_ms - query.period.from_ms, 28 * DAY_MS + 3_600_000);
  const long = query.bars.find((bar) => bar.from_day === "2026-10-25");
  assert.equal(long.to_ms - long.from_ms, 25 * 3_600_000);
  assert.ok(isMidnight(query.previous.from_ms));
  assert.equal(query.previous.from_day, "2026-09-16");
});

test("year: twelve bars, previous is the year before", () => {
  const now = new Date(2026, 11, 10, 12);
  const query = queryFor({ kind: "year", year: 2025 }, "ascent", now, 2020);
  assert.equal(query.metric, "ascent");
  assert.deepEqual(query.period, {
    from_ms: new Date(2025, 0, 1).getTime(),
    to_ms: new Date(2026, 0, 1).getTime(),
    from_day: "2025-01-01",
    to_day: "2026-01-01",
  });
  assert.deepEqual(query.previous, {
    from_ms: new Date(2024, 0, 1).getTime(),
    to_ms: new Date(2025, 0, 1).getTime(),
    from_day: "2024-01-01",
    to_day: "2025-01-01",
  });
  assert.equal(query.bars.length, 12);
  assert.equal(query.bars[0].from_day, "2025-01-01");
  assert.equal(query.bars[0].to_day, "2025-02-01");
  assert.equal(query.bars[2].to_day, "2025-04-01");
  assert.equal(query.bars[11].from_day, "2025-12-01");
  assert.equal(query.bars[11].to_day, "2026-01-01");
  assert.equal(query.bars[11].to_ms, new Date(2026, 0, 1).getTime());
  for (const bar of query.bars) assert.ok(isMidnight(bar.from_ms) && isMidnight(bar.to_ms));
});

test("current year: period and bars end with today, the previous year is whole", () => {
  const now = new Date(2026, 4, 10, 15, 30);
  const query = queryFor({ kind: "year", year: 2026 }, "distance", now, 2020);
  const tomorrow = new Date(2026, 4, 11).getTime();
  assert.equal(query.period.from_day, "2026-01-01");
  assert.equal(query.period.to_day, "2026-05-11");
  assert.equal(query.period.to_ms, tomorrow);
  assert.deepEqual(query.previous, {
    from_ms: new Date(2025, 0, 1).getTime(),
    to_ms: new Date(2026, 0, 1).getTime(),
    from_day: "2025-01-01",
    to_day: "2026-01-01",
  });
  // Twelve bars still; the running month ends with today, later ones are empty.
  assert.equal(query.bars.length, 12);
  assert.equal(query.bars[3].to_day, "2026-05-01");
  assert.equal(query.bars[4].from_day, "2026-05-01");
  assert.equal(query.bars[4].to_day, "2026-05-11");
  for (const bar of query.bars.slice(5)) {
    assert.equal(bar.from_ms, tomorrow);
    assert.equal(bar.to_ms, tomorrow);
    assert.equal(bar.from_day, "2026-05-11");
    assert.equal(bar.to_day, "2026-05-11");
  }
  for (const bar of query.bars) assert.ok(bar.to_ms <= query.period.to_ms && bar.from_ms <= bar.to_ms);
});

test("current year on its last day is the whole year", () => {
  const now = new Date(2026, 11, 31, 23, 59);
  const query = queryFor({ kind: "year", year: 2026 }, "distance", now, 2020);
  assert.equal(query.period.to_day, "2027-01-01");
  assert.equal(query.bars[11].from_day, "2026-12-01");
  assert.equal(query.bars[11].to_day, "2027-01-01");
});

test("all: the bar of the current year ends with today", () => {
  const now = new Date(2026, 4, 10, 15, 30);
  const query = queryFor({ kind: "all" }, "time", now, 2025);
  assert.deepEqual(
    query.bars.map((bar) => [bar.from_day, bar.to_day]),
    [
      ["2025-01-01", "2026-01-01"],
      ["2026-01-01", "2026-05-11"],
    ],
  );
  assert.equal(query.bars[1].to_ms, new Date(2026, 4, 11).getTime());
});

test("all: one bar per year from the first year, no period", () => {
  const now = new Date(2026, 11, 10, 12);
  const query = queryFor({ kind: "all" }, "time", now, 2023);
  assert.equal(query.period, null);
  assert.equal(query.previous, null);
  assert.deepEqual(
    query.bars.map((bar) => [bar.from_day, bar.to_day]),
    [
      ["2023-01-01", "2024-01-01"],
      ["2024-01-01", "2025-01-01"],
      ["2025-01-01", "2026-01-01"],
      ["2026-01-01", "2026-12-11"],
    ],
  );
  assert.equal(query.bars[0].from_ms, new Date(2023, 0, 1).getTime());
});

test("all: a first year after the current one or not a number gives one bar", () => {
  const now = new Date(2026, 11, 10, 12);
  for (const firstYear of [2030, NaN, Infinity, -Infinity]) {
    const query = queryFor({ kind: "all" }, "time", now, firstYear);
    assert.deepEqual(
      query.bars.map((bar) => bar.from_day),
      ["2026-01-01"],
      `firstYear ${firstYear}`,
    );
  }
});

test("barLabels has as many entries as bars", () => {
  const now = new Date(2026, 11, 10, 12);
  const choices = [{ kind: "weeks" }, { kind: "year", year: 2026 }, { kind: "all" }];
  for (const choice of choices) {
    for (const firstYear of [2019, 2026, 2031, NaN]) {
      const query = queryFor(choice, "time", now, firstYear);
      assert.equal(barLabels(choice, now, firstYear, MONTHS).length, query.bars.length);
    }
  }
});

test("barLabels: days of the month, months, years", () => {
  const now = new Date(2026, 11, 10, 12);
  const weeks = barLabels({ kind: "weeks" }, now, 2020, MONTHS);
  assert.equal(weeks[0], "13");
  assert.equal(weeks[18], "1");
  assert.equal(weeks[27], "10");
  assert.deepEqual(barLabels({ kind: "year", year: 2025 }, now, 2020, MONTHS), MONTHS);
  assert.deepEqual(barLabels({ kind: "all" }, now, 2024, MONTHS), ["2024", "2025", "2026"]);
});
