import test from "node:test";
import assert from "node:assert/strict";

const { prepare, momentAt } = await import("../../../../ui-shared/replay/replay-core.js");
const { Replay } = await import("../../../../ui-shared/replay/replay-view.js");

/** Stands in for MapLibre's LngLat, which the camera hook has to hand back. */
class LngLat {
  constructor(lng, lat) {
    this.lng = lng;
    this.lat = lat;
  }
}

/** Records every call; `setter: false` gives a MapLibre 5 map without setTransformCameraUpdate. */
function fakeMap({ setter = true } = {}) {
  const calls = [];
  const sources = new Map();
  const layers = new Map();
  const listeners = new Map();
  const record = (name, result) => (...args) => {
    calls.push([name, ...args]);
    return typeof result === "function" ? result(...args) : result;
  };
  const map = {
    calls,
    sources,
    layers,
    moving: false,
    zoom: 14.5,
    transformCameraUpdate: null,
    named: (name) => calls.filter((c) => c[0] === name),
    getStyle: record("getStyle", () => ({
      sources: { dem: { type: "raster-dem", tiles: ["x"], encoding: "terrarium", tileSize: 512, maxzoom: 13 } },
    })),
    addSource: record("addSource", (id, spec) => void sources.set(id, spec)),
    removeSource: record("removeSource", (id) => void sources.delete(id)),
    getSource: (id) => sources.get(id),
    addLayer: record("addLayer", (layer) => void layers.set(layer.id, layer)),
    removeLayer: record("removeLayer", (id) => void layers.delete(id)),
    getLayer: (id) => layers.get(id),
    setTerrain: record("setTerrain"),
    setSky: record("setSky"),
    getSky: () => undefined,
    getPitch: () => 0,
    getMaxPitch: () => 60,
    setMaxPitch: record("setMaxPitch"),
    setCenterClampedToGround: record("setCenterClampedToGround"),
    jumpTo: record("jumpTo"),
    easeTo: record("easeTo"),
    stop: record("stop"),
    triggerRepaint: record("triggerRepaint"),
    isMoving: () => map.moving,
    getZoom: () => map.zoom,
    on: record("on", (name, fn) => {
      if (!listeners.has(name)) listeners.set(name, new Set());
      listeners.get(name).add(fn);
    }),
    off: record("off", (name, fn) => void listeners.get(name)?.delete(fn)),
    fire: (name, extra) => {
      for (const fn of [...(listeners.get(name) ?? [])]) fn({ type: name, ...extra });
    },
    listening: () => [...listeners.values()].reduce((n, set) => n + set.size, 0),
    /** The installed camera hook, whichever way the map offers. */
    hook: () => map.transformCameraUpdate,
  };
  if (setter) map.setTransformCameraUpdate = record("setTransformCameraUpdate", (fn) => (map.transformCameraUpdate = fn));
  return map;
}

function fakeEnv() {
  let clock = 0;
  let next = 1;
  const waiting = new Map();
  return {
    requestFrame: (fn) => {
      waiting.set(next, fn);
      return next++;
    },
    cancelFrame: (id) => void waiting.delete(id),
    now: () => clock,
    advance: (ms) => (clock += ms),
    waiting: () => waiting.size,
    runFrame: () => {
      const frames = [...waiting.values()];
      waiting.clear();
      for (const fn of frames) fn(clock);
    },
  };
}

const MercatorCoordinate = { fromLngLat: ([lon, lat], alt) => ({ x: lon, y: lat, z: alt }) };

const flight = prepare(
  Array.from({ length: 10 }, (_, i) => ({ t: i * 10_000, lon: 13 + i * 0.001, lat: 47 + i * 0.0005, ele: 1000 + i * 10, ground: null })),
  { startMs: 0, endMs: 0, startGrounded: false, endGrounded: false },
);

function open(options, look) {
  const map = fakeMap(options);
  const env = fakeEnv();
  const states = [];
  const replay = new Replay(map, MercatorCoordinate, flight, (s) => states.push(s), env, look);
  return { map, env, states, replay };
}

const keysOf = (call) => Object.keys(call[1]).sort();

test("opening adds terrain from a source of its own and the layer", () => {
  const { map, replay, states } = open();
  assert.deepEqual(map.named("addSource")[0], [
    "addSource",
    "replay-dem",
    { type: "raster-dem", tiles: ["x"], encoding: "terrarium", tileSize: 512, maxzoom: 13 },
  ]);
  assert.deepEqual(map.named("setTerrain")[0], ["setTerrain", { source: "replay-dem", exaggeration: 1 }]);
  const layer = map.named("addLayer")[0][1];
  assert.equal(layer.id, "replay-flight");
  assert.equal(layer.type, "custom");
  assert.equal(layer.renderingMode, "3d");
  assert.deepEqual(map.named("setMaxPitch")[0], ["setMaxPitch", 85]);
  assert.deepEqual(map.named("setCenterClampedToGround")[0], ["setCenterClampedToGround", false]);
  const first = momentAt(flight, 0);
  assert.deepEqual(map.named("jumpTo")[0][1], { center: [first.lon, first.lat], elevation: first.shown, zoom: 14.5, pitch: 70 });
  assert.equal(map.named("setSky").length, 1);
  assert.equal(replay.state.playing, false);
  assert.equal(replay.state.camera, "follow");
  assert.equal(replay.state.speed, 10);
  assert.equal(replay.state.durationMs, 90_000);
  assert.equal(replay.state.aligned, false);
  assert.equal(states.length, 1);
});

test("without an elevation model the map stays flat and the rest runs", () => {
  const map = fakeMap();
  map.getStyle = () => ({ sources: {} });
  const env = fakeEnv();
  const replay = new Replay(map, MercatorCoordinate, flight, () => {}, env);
  assert.equal(map.named("addSource").length, 0);
  assert.equal(map.named("setTerrain").length, 0);
  assert.equal(map.named("addLayer").length, 1);
  replay.play();
  env.advance(100);
  env.runFrame();
  assert.equal(replay.state.ms, 1000);
  replay.close();
  assert.equal(map.named("removeSource").length, 0);
});

test("nothing is drawn at rest", () => {
  const { env, replay } = open();
  assert.equal(env.waiting(), 0);
  replay.play();
  assert.equal(env.waiting(), 1);
  replay.pause();
  assert.equal(env.waiting(), 0);
});

test("playing advances by the elapsed time times the speed", () => {
  const { env, replay } = open();
  replay.play();
  env.advance(100);
  env.runFrame();
  assert.equal(replay.state.ms, 1000);
  replay.setSpeed(60);
  env.advance(100);
  env.runFrame();
  assert.equal(replay.state.ms, 7000);
  assert.equal(env.waiting(), 1);
});

test("the end stops the replay, playing again starts at the front", () => {
  const { env, replay } = open();
  replay.play();
  // 90 s of flight at 10× in frames of 250 ms.
  for (let i = 0; i < 36; i++) {
    env.advance(250);
    env.runFrame();
  }
  assert.equal(replay.state.playing, false);
  assert.equal(replay.state.ms, replay.state.durationMs);
  assert.equal(env.waiting(), 0);
  replay.play();
  assert.equal(replay.state.ms, 0);
  assert.equal(replay.state.playing, true);
});

test("seek and step are clamped", () => {
  const { replay } = open();
  replay.seek(-1);
  assert.equal(replay.state.ms, 0);
  replay.seek(1e12);
  assert.equal(replay.state.ms, replay.state.durationMs);
  replay.seek(NaN);
  assert.equal(replay.state.ms, 0);
  replay.seek(5000);
  replay.step(10);
  assert.equal(replay.state.ms, 15_000);
  replay.step(-9999);
  assert.equal(replay.state.ms, 0);
  assert.deepEqual(replay.state.moment, momentAt(flight, 0));
});

test("setSpeed ignores other values", () => {
  const { replay } = open();
  replay.setSpeed(7);
  assert.equal(replay.state.speed, 10);
  replay.setSpeed(120);
  assert.equal(replay.state.speed, 120);
});

test("following centres the glider through the hook, and by jumpTo only at rest", () => {
  const { map, env, replay } = open();
  assert.equal(map.named("setTransformCameraUpdate").length, 1);
  const hook = map.hook();
  assert.equal(typeof hook, "function");

  replay.seek(25_000);
  const m = replay.state.moment;
  const proposed = { center: new LngLat(0, 0), zoom: 13, roll: 0, pitch: 50, bearing: 30, elevation: 0 };
  const result = hook(proposed);
  assert.deepEqual(Object.keys(result).sort(), ["center", "elevation"]);
  assert.ok(result.center instanceof LngLat);
  assert.equal(result.center.lng, m.lon);
  assert.equal(result.center.lat, m.lat);
  assert.equal(result.elevation, m.shown);

  replay.play();
  map.moving = true;
  map.calls.length = 0;
  for (let i = 0; i < 3; i++) {
    env.advance(100);
    env.runFrame();
  }
  for (const name of ["jumpTo", "easeTo", "stop"]) assert.equal(map.named(name).length, 0, name);
  assert.equal(map.named("triggerRepaint").length, 3);

  map.moving = false;
  map.calls.length = 0;
  for (let i = 0; i < 3; i++) {
    env.advance(100);
    env.runFrame();
  }
  const jumps = map.named("jumpTo");
  assert.equal(jumps.length, 3);
  for (const call of jumps) assert.deepEqual(keysOf(call), ["center", "elevation"]);
  const now = replay.state.moment;
  assert.deepEqual(jumps[2][1], { center: [now.lon, now.lat], elevation: now.shown });
  assert.equal(map.named("easeTo").length + map.named("stop").length, 0);
});

test("following does not jump while fingers lie on the map, so a pinch can start", () => {
  const { map, env, replay } = open();
  replay.play();
  const frames = () => {
    map.calls.length = 0;
    for (let i = 0; i < 3; i++) {
      env.advance(100);
      env.runFrame();
    }
    return map.named("jumpTo").length;
  };
  map.fire("touchstart", { originalEvent: { touches: [{}, {}] } });
  assert.equal(frames(), 0);
  assert.equal(map.named("triggerRepaint").length, 3);
  map.fire("touchend", { originalEvent: { touches: [{}] } });
  assert.equal(frames(), 0);
  map.fire("touchend", { originalEvent: { touches: [] } });
  assert.equal(frames(), 3);
  map.fire("touchstart", { originalEvent: { touches: [{}] } });
  map.fire("touchcancel", { originalEvent: { touches: [] } });
  assert.equal(frames(), 3);

  // "Follow" pressed with a finger still down jumps at once.
  replay.setCamera("free");
  map.fire("touchstart", { originalEvent: { touches: [{}] } });
  map.calls.length = 0;
  replay.setCamera("follow");
  assert.equal(map.named("jumpTo").length, 1);
});

test("a map without the setter gets the hook as a property", () => {
  const { map, replay } = open({ setter: false });
  assert.equal(typeof map.transformCameraUpdate, "function");
  replay.setCamera("free");
  assert.equal(map.transformCameraUpdate, null);
  replay.setCamera("follow");
  assert.equal(typeof map.transformCameraUpdate, "function");
  replay.close();
  assert.equal(map.transformCameraUpdate, null);
});

test("panning switches to free", () => {
  const { map, env, replay } = open();
  map.fire("rotatestart");
  map.fire("zoomstart");
  assert.equal(replay.state.camera, "follow");
  map.fire("dragstart");
  assert.equal(replay.state.camera, "free");
  assert.equal(map.hook(), null);
  assert.deepEqual(map.named("setTransformCameraUpdate").at(-1), ["setTransformCameraUpdate", null]);
  assert.deepEqual(map.named("setCenterClampedToGround").at(-1), ["setCenterClampedToGround", true]);
  map.fire("rotatestart");
  map.fire("zoomstart");
  assert.equal(replay.state.camera, "free");

  replay.play();
  map.calls.length = 0;
  env.advance(100);
  env.runFrame();
  assert.equal(map.named("jumpTo").length, 0);
  assert.equal(map.named("triggerRepaint").length, 1);
});

test("back to follow keeps bearing and pitch and the zoom it had while following", () => {
  const { map, replay } = open();
  // The last camera seen while following; free clamps the centre to the ground, which changes the zoom.
  map.hook()({ center: new LngLat(0, 0), zoom: 15.2, roll: 0, pitch: 70, bearing: 30, elevation: 0 });
  replay.setCamera("free");
  replay.seek(30_000);
  map.calls.length = 0;
  replay.setCamera("follow");
  assert.equal(replay.state.camera, "follow");
  const jumps = map.named("jumpTo");
  assert.equal(jumps.length, 1);
  const now = replay.state.moment;
  assert.deepEqual(jumps[0][1], { center: [now.lon, now.lat], elevation: now.shown, zoom: 15.2 });
  assert.deepEqual(map.named("setCenterClampedToGround"), [["setCenterClampedToGround", false]]);
  assert.equal(typeof map.hook(), "function");
});

test("a new style keeps the replay", () => {
  const { map, replay } = open();
  replay.seek(42_000);
  map.sources.clear();
  map.layers.clear();
  map.calls.length = 0;
  map.fire("style.load");
  assert.ok(map.getSource("replay-dem"));
  assert.ok(map.getLayer("replay-flight"));
  assert.deepEqual(map.named("setTerrain"), [["setTerrain", { source: "replay-dem", exaggeration: 1 }]]);
  assert.equal(map.named("setSky").length, 1);
  assert.equal(replay.state.ms, 42_000);
});

test("closing restores the map and stops the loop", () => {
  const { map, env, replay } = open();
  replay.play();
  const listened = map.named("on").length;
  assert.ok(listened > 0);
  map.calls.length = 0;
  replay.close();
  assert.deepEqual(map.named("removeLayer"), [["removeLayer", "replay-flight"]]);
  assert.deepEqual(map.named("setTerrain"), [["setTerrain", null]]);
  assert.deepEqual(map.named("removeSource"), [["removeSource", "replay-dem"]]);
  assert.deepEqual(map.named("setSky"), [["setSky", undefined]]);
  assert.deepEqual(map.named("setCenterClampedToGround"), [["setCenterClampedToGround", true]]);
  assert.deepEqual(map.named("setTransformCameraUpdate"), [["setTransformCameraUpdate", null]]);
  assert.equal(map.hook(), null);
  assert.deepEqual(map.named("jumpTo"), [["jumpTo", { pitch: 0 }]]);
  assert.deepEqual(map.named("setMaxPitch"), [["setMaxPitch", 60]]);
  assert.equal(map.named("on").length, 0);
  assert.ok(map.named("off").length >= listened);
  assert.equal(map.listening(), 0);
  assert.equal(env.waiting(), 0);
  assert.equal(replay.state.playing, false);

  map.calls.length = 0;
  replay.close();
  assert.equal(map.calls.length, 0);
});

test("every change reports the state", () => {
  const { env, replay, states } = open();
  const count = () => states.length;
  let before = count();
  const reports = (what, act) => {
    act();
    assert.ok(count() > before, what);
    before = count();
  };
  reports("seek", () => replay.seek(1000));
  reports("play", () => replay.play());
  reports("frame", () => {
    env.advance(16);
    env.runFrame();
  });
  reports("pause", () => replay.pause());
  reports("setSpeed", () => replay.setSpeed(30));
  reports("setCamera", () => replay.setCamera("free"));
  assert.equal(states.at(-1).camera, "free");
  assert.equal(states.at(-1).speed, 30);
});

/** A WebGL2 context that only counts calls: every create gives a new object, every check passes. */
function fakeGl() {
  const counts = {};
  const gl = new Proxy(
    {},
    {
      get: (_, name) => {
        if (typeof name !== "string") return undefined;
        if (/^[A-Z_]+$/.test(name)) return 1;
        if (name === "counts") return counts;
        return () => {
          counts[name] = (counts[name] ?? 0) + 1;
          if (name.startsWith("create")) return { made: name };
          if (name.endsWith("Parameter")) return true;
          if (name === "getAttribLocation") return 0;
          return undefined;
        };
      },
    },
  );
  return gl;
}

test("a style change adds the same layer again, which frees its old GL resources", () => {
  const { map, replay } = open();
  const layer = map.getLayer("replay-flight");
  const gl = fakeGl();
  layer.onAdd(map, gl);
  assert.equal(gl.counts.deleteProgram, undefined);

  // setStyle(…, { diff: false }) drops the layer without onRemove; style.load adds it back.
  map.layers.clear();
  map.fire("style.load");
  assert.equal(map.getLayer("replay-flight"), layer);
  layer.onAdd(map, gl);
  assert.equal(gl.counts.deleteProgram, 2);
  assert.equal(gl.counts.deleteVertexArray, 3);
  assert.equal(gl.counts.deleteBuffer, 3);

  layer.onRemove(map, gl);
  assert.equal(gl.counts.deleteProgram, 4);
  layer.onRemove(map, gl);
  assert.equal(gl.counts.deleteProgram, 4);
  replay.close();
});

test("closing frees the layer's GL resources when the style has dropped it", () => {
  const { map, replay } = open();
  const layer = map.getLayer("replay-flight");
  const gl = fakeGl();
  layer.onAdd(map, gl);
  map.layers.clear();
  replay.close();
  assert.equal(map.named("removeLayer").length, 0);
  assert.equal(gl.counts.deleteProgram, 2);
  assert.equal(gl.counts.deleteBuffer, 3);
});

test("the plumb line ends at the ground below the glider, at altitude 0 where it is unknown", () => {
  const grounded = prepare(
    Array.from({ length: 10 }, (_, i) => ({ t: i * 10_000, lon: 13 + i * 0.001, lat: 47, ele: 1000 + i * 10, ground: i < 5 ? 900 : null })),
    { startMs: 0, endMs: 0, startGrounded: false, endGrounded: false },
  );
  const map = fakeMap();
  const replay = new Replay(map, MercatorCoordinate, grounded, () => {}, fakeEnv());
  const layer = map.getLayer("replay-flight");
  replay.seek(20_000);
  assert.equal(layer.glider[2], replay.state.moment.shown);
  assert.equal(layer.plumbBottom, 900);
  replay.seek(80_000);
  assert.equal(layer.plumbBottom, 0);
  replay.close();
});

test("toggle plays and pauses", () => {
  const { replay } = open();
  replay.toggle();
  assert.equal(replay.state.playing, true);
  replay.toggle();
  assert.equal(replay.state.playing, false);
});

test("a stalled frame moves on by at most 250 ms of played time", () => {
  const { env, replay } = open();
  replay.play();
  env.advance(5000);
  env.runFrame();
  assert.equal(replay.state.ms, 2500);
});

test("closing clamps the centre to the ground before the terrain goes", () => {
  const { map, replay } = open();
  map.calls.length = 0;
  replay.close();
  const at = (name, arg) => map.calls.findIndex((c) => c[0] === name && c[1] === arg);
  assert.ok(at("setCenterClampedToGround", true) >= 0);
  assert.ok(at("setCenterClampedToGround", true) < at("setTerrain", null));
});

/** A map whose new style is still loading: no style, and sky and terrain refuse. */
function loading(map) {
  map.getStyle = () => undefined;
  const refuse = () => {
    throw new Error("Style is not done loading.");
  };
  map.setSky = refuse;
  map.setTerrain = refuse;
  map.addSource = refuse;
  map.removeSource = refuse;
  map.addLayer = refuse;
  map.removeLayer = refuse;
  return map;
}

test("closing while a style loads still gives the camera back", () => {
  const { map, replay } = open();
  const layer = map.getLayer("replay-flight");
  const gl = fakeGl();
  layer.onAdd(map, gl);
  map.layers.clear();
  map.sources.clear();
  loading(map);
  map.calls.length = 0;
  replay.close();
  assert.equal(map.hook(), null);
  assert.deepEqual(map.named("setCenterClampedToGround"), [["setCenterClampedToGround", true]]);
  assert.deepEqual(map.named("jumpTo"), [["jumpTo", { pitch: 0 }]]);
  assert.deepEqual(map.named("setMaxPitch"), [["setMaxPitch", 60]]);
  assert.equal(map.listening(), 0);
  assert.equal(gl.counts.deleteProgram, 2);
});

test("a new style puts the camera back at the glider's height while following, not in free", () => {
  // A new style drops the terrain and MapLibre sets the centre's elevation to 0; at rest
  // nothing else would move the camera back up to the glider.
  const { map, replay } = open();
  replay.seek(42_000);
  const now = momentAt(flight, 42_000);
  map.calls.length = 0;
  map.fire("style.load");
  assert.deepEqual(map.named("jumpTo"), [["jumpTo", { center: [now.lon, now.lat], elevation: now.shown }]]);
  replay.setCamera("free");
  map.calls.length = 0;
  map.fire("style.load");
  assert.equal(map.named("jumpTo").length, 0);
});

test("opening while a style loads waits for it, then installs", () => {
  const map = loading(fakeMap());
  const replay = new Replay(map, MercatorCoordinate, flight, () => {}, fakeEnv());
  assert.equal(map.getLayer("replay-flight"), undefined);
  assert.equal(typeof map.hook(), "function");
  const done = fakeMap();
  for (const name of ["getStyle", "setSky", "setTerrain", "addSource", "removeSource", "addLayer", "removeLayer"]) map[name] = done[name];
  map.fire("style.load");
  assert.ok(done.getLayer("replay-flight"));
  assert.ok(done.getSource("replay-dem"));
  replay.close();
});

test("follow pressed while the map still moves jumps back at once", () => {
  const { map, replay } = open();
  map.hook()({ center: new LngLat(0, 0), zoom: 15.2, roll: 0, pitch: 70, bearing: 30, elevation: 0 });
  replay.setCamera("free");
  map.moving = true;
  map.calls.length = 0;
  replay.setCamera("follow");
  const now = replay.state.moment;
  assert.deepEqual(map.named("jumpTo"), [["jumpTo", { center: [now.lon, now.lat], elevation: now.shown, zoom: 15.2 }]]);
});

test("a zoom made in free after a drag carries over, the clamp's jump at the drag's end does not", () => {
  const { map, replay } = open();
  map.hook()({ center: new LngLat(0, 0), zoom: 15.2, roll: 0, pitch: 70, bearing: 30, elevation: 0 });
  // A drag: the map moves when it switches; MapLibre changes the zoom at the drag's end.
  map.moving = true;
  map.fire("dragstart");
  assert.equal(replay.state.camera, "free");
  map.zoom = 13.9;
  map.moving = false;
  map.fire("moveend");
  // Then the wheel in free, by +0.7.
  map.zoom = 14.6;
  map.fire("moveend");
  map.calls.length = 0;
  replay.setCamera("follow");
  const jump = map.named("jumpTo")[0][1];
  assert.ok(Math.abs(jump.zoom - 15.9) < 1e-9, String(jump.zoom));
  assert.equal(map.listening(), 5); // style.load, dragstart and the three touch events
});

test("a zoom made in free after the button carries over", () => {
  const { map, replay } = open();
  map.hook()({ center: new LngLat(0, 0), zoom: 15.2, roll: 0, pitch: 70, bearing: 30, elevation: 0 });
  map.zoom = 15.0;
  // MapLibre puts the centre onto the ground at the end of an animation with freezeElevation.
  map.easeTo = (options) => {
    map.calls.push(["easeTo", options]);
    map.zoom = 13.0;
  };
  replay.setCamera("free");
  assert.deepEqual(map.named("easeTo"), [["easeTo", { duration: 0, freezeElevation: true }]]);
  // The wheel in free, by +1.5.
  map.zoom = 14.5;
  map.calls.length = 0;
  replay.setCamera("follow");
  const jump = map.named("jumpTo")[0][1];
  assert.ok(Math.abs(jump.zoom - 16.7) < 1e-9, String(jump.zoom));
});

test("back to follow before the drag has ended keeps the follow zoom", () => {
  const { map, replay } = open();
  map.hook()({ center: new LngLat(0, 0), zoom: 15.2, roll: 0, pitch: 70, bearing: 30, elevation: 0 });
  map.moving = true;
  map.fire("dragstart");
  map.zoom = 12;
  map.calls.length = 0;
  replay.setCamera("follow");
  assert.equal(map.named("jumpTo")[0][1].zoom, 15.2);
  // The drag's end comes later and no longer counts.
  map.fire("moveend");
  assert.equal(map.listening(), 5); // style.load, dragstart and the three touch events
});

test("without a camera seen while following, the way back sets no zoom", () => {
  const { map, replay } = open();
  replay.setCamera("free");
  map.zoom = 10;
  map.calls.length = 0;
  replay.setCamera("follow");
  assert.deepEqual(keysOf(map.named("jumpTo")[0]), ["center", "elevation"]);
});

test("a two-finger dragstart keeps following", () => {
  const two = open();
  two.map.fire("dragstart", { originalEvent: { touches: { length: 2 } } });
  assert.equal(two.replay.state.camera, "follow");
  const one = open();
  one.map.fire("dragstart", { originalEvent: { touches: { length: 1 } } });
  assert.equal(one.replay.state.camera, "free");
  const none = open();
  none.map.fire("dragstart");
  assert.equal(none.replay.state.camera, "free");
});

test("a given sky is used and the old one restored", () => {
  const sky = { "sky-color": "#000000" };
  const { map, replay } = open(undefined, { sky });
  assert.deepEqual(map.named("setSky"), [["setSky", sky]]);
  assert.equal(map.named("setSky")[0][1], sky);
  map.calls.length = 0;
  replay.close();
  assert.deepEqual(map.named("setSky"), [["setSky", undefined]]);
});

test("an opening that throws part-way gives the map back and rethrows", () => {
  const map = fakeMap();
  map.addLayer = () => {
    throw new Error("shader did not compile");
  };
  assert.throws(
    () => new Replay(map, MercatorCoordinate, flight, () => {}, fakeEnv()),
    /shader did not compile/,
  );
  assert.equal(map.named("setTerrain").at(-1)[1], null);
  assert.equal(map.sources.size, 0);
  assert.deepEqual(map.named("setMaxPitch").at(-1), ["setMaxPitch", 60]);
  assert.deepEqual(map.named("setSky").at(-1), ["setSky", undefined]);
  assert.deepEqual(map.named("setCenterClampedToGround").at(-1), ["setCenterClampedToGround", true]);
  assert.equal(map.hook(), null);
  assert.equal(map.listening(), 0);
});
