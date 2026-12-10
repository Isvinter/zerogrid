import test from "node:test";
import assert from "node:assert/strict";

const { barHeights } = await import("../src/stats-chart.ts");

test("heights are relative to the largest value", () => {
  assert.deepEqual(barHeights([0, 5, 10]), [0, 0.5, 1]);
});

test("all zero stays all zero", () => {
  assert.deepEqual(barHeights([0, 0]), [0, 0]);
});

test("a value that is not a number counts as zero", () => {
  assert.deepEqual(barHeights([NaN, 4]), [0, 1]);
});

test("no bars, no heights", () => {
  assert.deepEqual(barHeights([]), []);
});

test("negative and infinite values count as zero", () => {
  assert.deepEqual(barHeights([-3, Infinity, 2]), [0, 0, 1]);
});
