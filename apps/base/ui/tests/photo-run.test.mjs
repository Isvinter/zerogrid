import test from "node:test";
import assert from "node:assert/strict";

const { LabelRun } = await import("../src/photo-run.ts");

const LOOK_MS = 30;
const settle = () => new Promise((resolve) => setTimeout(resolve, 2));
const pause = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

function later() {
  const it = {};
  it.promise = new Promise((resolve, reject) => Object.assign(it, { resolve, reject }));
  return it;
}

/** A run whose core answers `core.state`, and a view that reads the state whenever it is told to look. */
function runWith(state = {}) {
  const core = { state: { labelled: 0, all: 24, missing_files: 0, running: null, problem: null, ...state }, starts: [], stops: 0, reads: 0 };
  const seen = { drawn: 0, looks: 0 };
  const run = new LabelRun(
    {
      start: (tours) => (core.starts.push({ tours, ...later() }), core.starts.at(-1).promise),
      stop: async () => void core.stops++,
      state: async () => (core.reads++, core.state),
    },
    LOOK_MS,
  );
  run.follow({ draw: () => seen.drawn++, look: () => (seen.looks++, void run.look(["t"])) });
  return { run, core, seen };
}

test("many events ask for the labels only now and then", async () => {
  const { run, core, seen } = runWith();
  core.state = { ...core.state, running: { done: 0, total: 24 } };
  for (let done = 1; done <= 10; done++) run.told({ done, total: 24 });
  assert.equal(run.running.done, 10);
  assert.equal(seen.drawn, 10);
  assert.equal(core.reads, 0);
  await pause(LOOK_MS * 2);
  assert.equal(core.reads, 1);
});

test("the end is found by the look after the last event, with its problem", async () => {
  const { run, core } = runWith();
  run.told({ done: 3, total: 24 });
  core.state = { ...core.state, problem: "model_gone" };
  await pause(LOOK_MS * 2);
  assert.equal(run.running, null);
  assert.equal(run.problem, "model_gone");
});

test("after the last photo the look does not wait", async () => {
  const { run, core } = runWith();
  run.told({ done: 24, total: 24 });
  await settle();
  assert.equal(core.reads, 1);
  assert.equal(run.running, null);
});

test("an answer older than an event does not take the run back", async () => {
  const { run } = runWith();
  const look = run.look(["t"]);
  run.told({ done: 1, total: 24 });
  await look;
  assert.equal(run.running.done, 1);
});

test("a run just started shows before the first event, and covers its tours", async () => {
  const { run, core, seen } = runWith();
  const started = run.start(["t"]);
  assert.equal(run.busy(), true);
  assert.equal(run.running, null);
  assert.equal(run.covers(["t"]), true);
  assert.equal(run.covers(["t", "u"]), false);
  assert.equal(run.covers(null), false);
  core.state = { ...core.state, running: { done: 0, total: 24 } };
  core.starts[0].resolve();
  await started;
  await settle();
  assert.equal(seen.looks, 1);
  assert.equal(run.running.total, 24);
  assert.equal(run.busy(), true);
  core.state = { ...core.state, running: null };
  await run.look(["t"]);
  assert.equal(run.busy(), false);
  assert.equal(run.covers(["t"]), false);
});

test("a run over all photos covers every tour", async () => {
  const { run, core } = runWith({ running: { done: 0, total: 24 } });
  const started = run.start(null);
  core.starts[0].resolve();
  await started;
  await settle();
  assert.equal(run.covers(["t"]), true);
  assert.equal(run.covers(null), true);
});

test("a start without a model tells why, until the next one", async () => {
  const { run, core } = runWith();
  const started = run.start(["t"]);
  core.state = { ...core.state, problem: "ollama_silent" };
  core.starts[0].reject({ code: "ollama_silent", message: "" });
  await started;
  await settle();
  assert.equal(run.busy(), false);
  assert.equal(run.problem, "ollama_silent");
  void run.start(["t"]);
  assert.equal(run.problem, null);
});

test("a stopped run is over at once, also if its last event comes later", async () => {
  const { run, core } = runWith({ running: { done: 3, total: 24 } });
  run.told({ done: 3, total: 24 });
  core.state = { ...core.state, running: null };
  await run.stop();
  assert.equal(core.stops, 1);
  assert.equal(run.busy(), false);
  run.told({ done: 3, total: 24 });
  assert.equal(run.busy(), false);
  // A run that began by itself afterwards is found.
  core.state = { ...core.state, running: { done: 0, total: 5 } };
  await pause(LOOK_MS * 2);
  assert.equal(run.running.total, 5);
});

test("nothing of the last account stays", async () => {
  const { run, core } = runWith();
  const started = run.start(["t"]);
  const look = run.look(["t"]);
  run.told({ done: 1, total: 24 });
  run.reset();
  assert.equal(run.busy(), false);
  core.starts[0].reject({ code: "not_signed_in", message: "" });
  assert.equal(await started, undefined);
  assert.equal(await look, null);
  assert.equal(run.problem, null);
});

test("two clicks are one start", () => {
  const { run, core } = runWith();
  void run.start(["t"]);
  void run.start(["t"]);
  assert.equal(core.starts.length, 1);
});

test("a run that waits goes on, though it tells the same photo again", async () => {
  const { run, core, seen } = runWith({ running: { done: 3, total: 24, waiting: true } });
  run.told({ done: 3, total: 24, waiting: false });
  run.told({ done: 3, total: 24, waiting: true });
  assert.equal(run.busy(), true);
  assert.equal(run.running.waiting, true);
  assert.equal(seen.looks, 0);
  await pause(LOOK_MS * 2);
  assert.equal(core.reads, 1);
  assert.equal(run.busy(), true);
  // Not even the last photo is the end: another tour may have joined.
  core.state = { ...core.state, running: { done: 24, total: 30, waiting: false } };
  run.told({ done: 24, total: 24, waiting: false });
  await settle();
  assert.equal(run.running.total, 30);
});

test("a second tour joins while the first start still looks for the model", async () => {
  const { run, core } = runWith({ running: { done: 0, total: 30 } });
  const first = run.start(["t"]);
  const second = run.start(["u"]);
  assert.deepEqual(core.starts.map(({ tours }) => tours), [["t"], ["u"]]);
  assert.equal(run.covers(["t", "u"]), true);
  core.starts[1].resolve();
  await second;
  core.starts[0].resolve();
  await first;
  await settle();
  assert.equal(run.running.total, 30);
});

test("photos that come during a run are not covered", async () => {
  const { run, core } = runWith({ running: { done: 0, total: 24 } });
  const start = async (tours) => {
    const started = run.start(tours);
    core.starts.at(-1).resolve();
    await started;
    await settle();
  };
  await start(["t", "u"]);
  run.photosChanged(["t"]);
  assert.equal(run.covers(["t"]), false);
  assert.equal(run.covers(["u"]), true);
  await start(null);
  assert.equal(run.covers(null), true);
  run.photosChanged(["t"]);
  assert.equal(run.covers(["t"]), false);
  assert.equal(run.covers(["u"]), true);
  assert.equal(run.covers(null), false);
  await start(["t"]);
  assert.equal(run.covers(["t"]), true);
  run.photosChanged(null);
  assert.equal(run.covers(["u"]), false);
});

test("a problem that is solved is not told again, but a new one is", async () => {
  const { run, core, seen } = runWith({ problem: "ollama_silent" });
  await run.look(["t"]);
  assert.equal(run.problem, "ollama_silent");
  run.solved(["model_gone", "ollama_silent"]);
  assert.equal(run.problem, null);
  assert.equal(seen.drawn, 1);
  await run.look(["t"]);
  assert.equal(run.problem, null);
  // What has nothing to do with the models stays.
  core.state = { ...core.state, problem: "io" };
  await run.look(["t"]);
  assert.equal(run.problem, "io");
  core.state = { ...core.state, problem: "ollama_silent" };
  run.told({ done: 1, total: 24 });
  await pause(LOOK_MS * 2);
  assert.equal(run.problem, "ollama_silent");
});

test("an event after a stop draws nothing", async () => {
  const { run, core, seen } = runWith({ running: { done: 3, total: 24 } });
  run.told({ done: 3, total: 24 });
  core.state = { ...core.state, running: null };
  await run.stop();
  const { drawn } = seen;
  run.told({ done: 3, total: 24 });
  assert.equal(seen.drawn, drawn);
});

test("a run for the whole library covers tours and folders, one for the tours not the folders", async () => {
  const starts = [];
  const state = { labelled: 0, all: 9, running: { done: 0, total: 9 }, problem: null };
  const core = { start: async (scope) => void starts.push(scope), stop: async () => {}, state: async () => state, library: async () => ({ ...state, away: 2, seconds_each: 3 }) };
  const run = new LabelRun(core, LOOK_MS);
  await run.start(null);
  assert.equal(run.covers(null), true);
  assert.equal(run.covers("library"), false);
  await run.start("library");
  assert.deepEqual(starts, [null, "library"]);
  assert.ok(run.covers("library") && run.covers(null) && run.covers(["t"]));
  assert.equal((await run.lookLibrary()).away, 2);
  run.photosChanged(["t"]);
  assert.equal(run.covers("library"), false);
  await run.start("library");
  run.photosChanged(null);
  assert.equal(run.covers("library"), false);
  await run.start("library");
  await run.stop();
  assert.equal(run.covers("library"), false);
});

test("what another account knows of the library is dropped", async () => {
  const answer = later();
  const run = new LabelRun({ start: async () => {}, stop: async () => {}, state: async () => ({}), library: () => answer.promise }, LOOK_MS);
  const look = run.lookLibrary();
  run.reset();
  answer.resolve({ labelled: 1, all: 2, away: 0, seconds_each: 2, running: { done: 1, total: 2 }, problem: null });
  assert.equal(await look, null);
  assert.equal(run.running, null);
});

test("photos that came to the library while nobody looked are unknown to its run", async () => {
  const state = { labelled: 0, all: 9, away: 0, seconds_each: 2, running: { done: 0, total: 9 }, problem: null };
  const run = new LabelRun({ start: async () => {}, stop: async () => {}, state: async () => state, library: async () => ({ ...state }) }, LOOK_MS);
  await run.lookLibrary();
  // Others that came before the start are part of it.
  state.all = 12;
  await run.start("library");
  await run.lookLibrary();
  assert.equal(run.covers("library"), true);
  state.all = 15;
  await run.lookLibrary();
  assert.equal(run.covers("library"), false);
  await run.start("library");
  assert.equal(run.covers("library"), true);
  // Nothing of the last account counts.
  run.reset();
  state.all = 40;
  await run.start("library");
  await run.lookLibrary();
  assert.equal(run.covers("library"), true);
});
