// @ts-check
// Map part of the 3D flight replay: puts terrain, sky and a WebGL layer with the flight into a
// MapLibre map and runs playback and camera. Plain ES module; MapLibre itself is passed in, so
// Base (MapLibre 6) and Sky (MapLibre 5, no bundler) can load the same file.

import { DEFAULT_SPEED, SPEEDS, STRIDE, momentAt, ribbon } from "./replay-core.js";

/**
 * @typedef {import("./replay-core.js").Flight} Flight
 * @typedef {import("./replay-core.js").Fix} Fix
 * @typedef {import("./replay-core.js").Moment} Moment
 * @typedef {"follow" | "free"} CameraMode
 * @typedef {{ ms: number, durationMs: number, playing: boolean, speed: number, camera: CameraMode,
 *   aligned: boolean, moment: Moment }} ReplayState
 * @typedef {{ x: number, y: number, z: number }} Mercator
 * @typedef {{ fromLngLat: (lngLat: [number, number], altitude: number) => Mercator }} MercatorCoordinateClass
 * @typedef {{ lng: number, lat: number }} LngLatLike
 * @typedef {(next: { center: LngLatLike, zoom: number, roll: number, pitch: number, bearing: number,
 *   elevation: number }) => { center?: LngLatLike, elevation?: number }} CameraHook
 * @typedef {{ requestFrame: (callback: (time: number) => void) => number, cancelFrame: (id: number) => void,
 *   now: () => number }} Env
 * @typedef {{ id: string, type: "custom", renderingMode: "3d",
 *   onAdd: (map: unknown, gl: WebGL2RenderingContext) => void,
 *   render: (gl: WebGL2RenderingContext, input: { defaultProjectionData: { mainMatrix: ArrayLike<number> } }) => void,
 *   onRemove: (map: unknown, gl: WebGL2RenderingContext) => void }} CustomLayer
 *
 * The part of a MapLibre map (5 or 6) the replay uses.
 * @typedef {object} ReplayMap
 * @property {() => { sources: Record<string, any> }} getStyle
 * @property {(id: string, source: object) => void} addSource
 * @property {(id: string) => void} removeSource
 * @property {(id: string) => unknown} getSource
 * @property {(layer: CustomLayer) => void} addLayer
 * @property {(id: string) => void} removeLayer
 * @property {(id: string) => unknown} getLayer
 * @property {(terrain: { source: string, exaggeration: number } | null) => void} setTerrain
 * @property {(sky: any) => void} setSky
 * @property {() => any} [getSky]
 * @property {() => number} getPitch
 * @property {() => number} getMaxPitch
 * @property {(pitch: number) => void} setMaxPitch
 * @property {(clamped: boolean) => void} setCenterClampedToGround
 * @property {(options: { center?: [number, number], elevation?: number, zoom?: number, pitch?: number }) => void} jumpTo
 * @property {(options: { duration: number, freezeElevation: boolean }) => void} easeTo
 * @property {() => void} triggerRepaint
 * @property {() => boolean} isMoving
 * @property {() => number} getZoom
 * @property {(name: string, listener: (event?: any) => void) => void} on
 * @property {(name: string, listener: (event?: any) => void) => void} off
 * @property {(hook: CameraHook | null) => void} [setTransformCameraUpdate] MapLibre 6
 * @property {CameraHook | null} [transformCameraUpdate] MapLibre 5
 */

const SOURCE = "replay-dem";
const LAYER = "replay-flight";
const START_PITCH = 70;
const START_ZOOM = 14.5;
const MAX_PITCH = 85;
/** The map's touch events that tell how many fingers lie on it. */
const TOUCH_EVENTS = ["touchstart", "touchend", "touchcancel"];
/** The most real time one played frame counts. */
const MAX_FRAME_MS = 250;
const SKY = {
  "sky-color": "#6fa8dc",
  "horizon-color": "#dfeaf5",
  "fog-color": "#dfeaf5",
  "sky-horizon-blend": 0.6,
  "horizon-fog-blend": 0.6,
  "fog-ground-blend": 0.85,
};
// The flown track is the main thing in the picture: a strong line on a dark casing. The casing is
// dark because the line is nearly white around zero climb.
const LINE_PX = 4.5;
const CASING_PX = 7.5;
/** The part still to come and the gaps stay as thin as before. */
const FAINT_PX = 3;
const PLUMB_PX = 1.5;
const GLIDER_PX = 16;
/** Per plumb vertex: 1 where it lies at the glider, 0 where it lies at the ground (as `ribbon` orders them). */
const PLUMB_AT_GLIDER = [1, 1, 0, 0, 1, 0];

const LINE_VS = `#version 300 es
uniform mat4 u_matrix;
uniform vec2 u_view;
uniform float u_width;
in vec3 a_pos;
in vec3 a_other;
in float a_side;
in float a_time;
in vec3 a_color;
in float a_gap;
out float v_time;
out vec3 v_color;
out float v_gap;
void main() {
  vec4 p = u_matrix * vec4(a_pos, 1.0);
  vec4 q = u_matrix * vec4(a_other, 1.0);
  vec2 d = (q.xy / q.w - p.xy / p.w) * u_view;
  float len = length(d);
  vec2 n = len > 1e-6 ? vec2(-d.y, d.x) / len : vec2(0.0, 1.0);
  float width = a_gap > 0.5 ? u_width * 0.5 : u_width;
  p.xy += n * a_side * width / u_view * p.w;
  gl_Position = p;
  v_time = a_time;
  v_color = a_color;
  v_gap = a_gap;
}`;

// Flown part in its climb colour, the part still to come pale grey, gaps thin and grey. One pass
// draws the solid parts (u_faint 0), the other the pale ones (u_faint 1). highp: mediump is 16 bit
// on Apple GPUs, too coarse for the seconds of a long flight.
const LINE_FS = `#version 300 es
precision highp float;
uniform float u_now;
uniform float u_alpha;
uniform float u_faint;
uniform float u_casing;
in float v_time;
in vec3 v_color;
in float v_gap;
out vec4 color;
void main() {
  bool gap = v_gap > 0.5;
  bool faint = gap || v_time > u_now;
  if (faint != (u_faint > 0.5)) discard;
  vec3 rgb = v_color;
  float a = 1.0;
  if (gap) { rgb = vec3(0.85); a = 0.4; }
  else if (faint) { rgb = vec3(0.85); a = 0.25; }
  if (u_casing > 0.5) rgb = vec3(0.1, 0.12, 0.16);
  a *= u_alpha;
  color = vec4(rgb * a, a);
}`;

const DOT_VS = `#version 300 es
uniform mat4 u_matrix;
uniform float u_size;
in vec3 a_pos;
void main() {
  gl_Position = u_matrix * vec4(a_pos, 1.0);
  gl_PointSize = u_size;
}`;

const DOT_FS = `#version 300 es
precision mediump float;
out vec4 color;
void main() {
  float r = length(gl_PointCoord - 0.5) * 2.0;
  if (r > 1.0) discard;
  color = r > 0.7 ? vec4(1.0) : vec4(0.9, 0.15, 0.1, 1.0);
}`;

/** @param {WebGL2RenderingContext} gl @param {string} vs @param {string} fs */
function program(gl, vs, fs) {
  const made = /** @type {WebGLProgram} */ (gl.createProgram());
  for (const [type, source] of /** @type {const} */ ([[gl.VERTEX_SHADER, vs], [gl.FRAGMENT_SHADER, fs]])) {
    const shader = /** @type {WebGLShader} */ (gl.createShader(type));
    gl.shaderSource(shader, source);
    gl.compileShader(shader);
    if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(shader) ?? "shader");
    gl.attachShader(made, shader);
    gl.deleteShader(shader);
  }
  gl.linkProgram(made);
  if (!gl.getProgramParameter(made, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(made) ?? "link");
  return made;
}

/**
 * The flight in the air: ribbon, glider and its plumb line down to the ground below it (down to
 * altitude 0 where the ground is unknown). Positions are relative to the first fix: whole-world
 * mercator coordinates as 32-bit floats would jitter by metres. The terrain hides what lies
 * behind or below it. MapLibre calls onAdd/render/onRemove; the replay may call release.
 * @implements {CustomLayer}
 */
class FlightLayer {
  id = LAYER;
  type = /** @type {const} */ ("custom");
  renderingMode = /** @type {const} */ ("3d");
  /** Seconds since the first fix. */
  nowS = 0;
  /** The glider relative to the origin. */
  glider = new Float32Array(3);
  /** Mercator z of the lower end of the plumb line. */
  plumbBottom = 0;

  /** @param {Mercator} origin @param {Float32Array} track */
  constructor(origin, track) {
    this.origin = origin;
    this.track = track;
    this.matrix = new Float32Array(16);
    // The plumb line as one ribbon segment; colour white, time -1 so it always counts as flown.
    this.plumb = new Float32Array(6 * STRIDE);
    for (let v = 0; v < 6; v++) {
      this.plumb[v * STRIDE + 6] = v === 1 || v === 5 ? -1 : 1;
      this.plumb[v * STRIDE + 7] = -1;
      this.plumb.set([1, 1, 1], v * STRIDE + 8);
    }
    /**
     * The context of the last onAdd while resources are held, for a release without MapLibre.
     * @type {WebGL2RenderingContext | null}
     */
    this.gl = null;
  }

  /** @param {unknown} _map @param {WebGL2RenderingContext} gl */
  onAdd(_map, gl) {
    // MapLibre adds the same layer again after a style change without calling onRemove first.
    this.release();
    this.gl = gl;
    this.line = program(gl, LINE_VS, LINE_FS);
    this.dot = program(gl, DOT_VS, DOT_FS);
    const line = this.line;
    this.u = {
      matrix: gl.getUniformLocation(line, "u_matrix"),
      view: gl.getUniformLocation(line, "u_view"),
      width: gl.getUniformLocation(line, "u_width"),
      now: gl.getUniformLocation(line, "u_now"),
      alpha: gl.getUniformLocation(line, "u_alpha"),
      faint: gl.getUniformLocation(line, "u_faint"),
      casing: gl.getUniformLocation(line, "u_casing"),
      dotMatrix: gl.getUniformLocation(this.dot, "u_matrix"),
      dotSize: gl.getUniformLocation(this.dot, "u_size"),
    };
    /** @param {Float32Array} data @param {number} usage */
    const lineVao = (data, usage) => {
      const vao = /** @type {WebGLVertexArrayObject} */ (gl.createVertexArray());
      const buffer = /** @type {WebGLBuffer} */ (gl.createBuffer());
      gl.bindVertexArray(vao);
      gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
      gl.bufferData(gl.ARRAY_BUFFER, data, usage);
      /** @param {string} name @param {number} size @param {number} offset */
      const attribute = (name, size, offset) => {
        const at = gl.getAttribLocation(line, name);
        gl.enableVertexAttribArray(at);
        gl.vertexAttribPointer(at, size, gl.FLOAT, false, STRIDE * 4, offset * 4);
      };
      attribute("a_pos", 3, 0);
      attribute("a_other", 3, 3);
      attribute("a_side", 1, 6);
      attribute("a_time", 1, 7);
      attribute("a_color", 3, 8);
      attribute("a_gap", 1, 11);
      return { vao, buffer };
    };
    this.trackGl = lineVao(this.track, gl.STATIC_DRAW);
    this.plumbGl = lineVao(this.plumb, gl.DYNAMIC_DRAW);
    const dotVao = /** @type {WebGLVertexArrayObject} */ (gl.createVertexArray());
    const dotBuffer = /** @type {WebGLBuffer} */ (gl.createBuffer());
    gl.bindVertexArray(dotVao);
    gl.bindBuffer(gl.ARRAY_BUFFER, dotBuffer);
    gl.bufferData(gl.ARRAY_BUFFER, this.glider, gl.DYNAMIC_DRAW);
    const at = gl.getAttribLocation(this.dot, "a_pos");
    gl.enableVertexAttribArray(at);
    gl.vertexAttribPointer(at, 3, gl.FLOAT, false, 0, 0);
    gl.bindVertexArray(null);
    this.dotGl = { vao: dotVao, buffer: dotBuffer };
  }

  /**
   * @param {WebGL2RenderingContext} gl
   * @param {{ defaultProjectionData: { mainMatrix: ArrayLike<number> } }} input
   */
  render(gl, input) {
    const { line, dot, u, trackGl, plumbGl, dotGl, matrix, plumb, glider } = this;
    if (!line || !dot || !u || !trackGl || !plumbGl || !dotGl) return;
    // matrix · translate(origin), in doubles, before it becomes 32-bit floats.
    const m = input.defaultProjectionData.mainMatrix;
    const { x, y } = this.origin;
    for (let i = 0; i < 12; i++) matrix[i] = m[i];
    for (let row = 0; row < 4; row++) matrix[12 + row] = m[row] * x + m[4 + row] * y + m[12 + row];
    const ratio = globalThis.devicePixelRatio || 1;

    // Plumb line from the glider down to the ground; sides and colour are set once.
    const gx = glider[0];
    const gy = glider[1];
    const gz = glider[2];
    const bz = this.plumbBottom;
    for (let v = 0; v < 6; v++) {
      const o = v * STRIDE;
      const top = PLUMB_AT_GLIDER[v];
      plumb[o] = gx; plumb[o + 1] = gy; plumb[o + 2] = top ? gz : bz;
      plumb[o + 3] = gx; plumb[o + 4] = gy; plumb[o + 5] = top ? bz : gz;
    }

    gl.enable(gl.DEPTH_TEST);
    gl.depthFunc(gl.LEQUAL);
    gl.depthMask(true);
    gl.enable(gl.BLEND);
    gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
    gl.disable(gl.CULL_FACE);

    gl.useProgram(line);
    gl.uniformMatrix4fv(u.matrix, false, matrix);
    gl.uniform2f(u.view, gl.drawingBufferWidth, gl.drawingBufferHeight);
    gl.uniform1f(u.now, this.nowS);
    gl.uniform1f(u.faint, 0);
    gl.uniform1f(u.casing, 0);

    // Solid parts first, writing depth: plumb line (always flown) and the flown track.
    gl.bindVertexArray(plumbGl.vao);
    gl.bindBuffer(gl.ARRAY_BUFFER, plumbGl.buffer);
    gl.bufferSubData(gl.ARRAY_BUFFER, 0, plumb);
    gl.uniform1f(u.width, PLUMB_PX * ratio);
    gl.uniform1f(u.alpha, 0.8);
    gl.drawArrays(gl.TRIANGLES, 0, 6);

    const vertices = this.track.length / STRIDE;
    gl.bindVertexArray(trackGl.vao);
    // The casing of the flown track writes no depth, so it lies below every part of the line.
    gl.depthMask(false);
    gl.uniform1f(u.casing, 1);
    gl.uniform1f(u.width, CASING_PX * ratio);
    gl.uniform1f(u.alpha, 0.85);
    gl.drawArrays(gl.TRIANGLES, 0, vertices);
    gl.depthMask(true);
    gl.uniform1f(u.casing, 0);
    gl.uniform1f(u.width, LINE_PX * ratio);
    gl.uniform1f(u.alpha, 1);
    gl.drawArrays(gl.TRIANGLES, 0, vertices);

    gl.useProgram(dot);
    gl.uniformMatrix4fv(u.dotMatrix, false, matrix);
    gl.uniform1f(u.dotSize, GLIDER_PX * ratio);
    gl.bindVertexArray(dotGl.vao);
    gl.bindBuffer(gl.ARRAY_BUFFER, dotGl.buffer);
    gl.bufferSubData(gl.ARRAY_BUFFER, 0, glider);
    gl.drawArrays(gl.POINTS, 0, 1);

    // Then the pale parts (still to come, gaps) without writing depth: they must not hide the glider.
    gl.depthMask(false);
    gl.useProgram(line);
    gl.uniform1f(u.faint, 1);
    gl.uniform1f(u.width, FAINT_PX * ratio);
    gl.bindVertexArray(trackGl.vao);
    gl.drawArrays(gl.TRIANGLES, 0, vertices);
    gl.depthMask(true);
    gl.bindVertexArray(null);
  }

  onRemove() {
    this.release();
  }

  /** Deletes the programs, buffers and VAOs of the last onAdd, if any. */
  release() {
    const { gl } = this;
    if (!gl) return;
    for (const p of [this.line, this.dot]) if (p) gl.deleteProgram(p);
    for (const part of [this.trackGl, this.plumbGl, this.dotGl]) {
      if (!part) continue;
      gl.deleteVertexArray(part.vao);
      gl.deleteBuffer(part.buffer);
    }
    this.line = this.dot = undefined;
    this.trackGl = this.plumbGl = this.dotGl = undefined;
    this.u = undefined;
    this.gl = null;
  }
}

/** Playback and camera of one flight on a map. Draws only while playing or when something changed. */
export class Replay {
  /**
   * @param {ReplayMap} map
   * @param {MercatorCoordinateClass} MercatorCoordinate
   * @param {Flight} flight
   * @param {(state: ReplayState) => void} onState
   * @param {Env} [env]
   * @param {{ sky?: object }} [look] `sky`: the sky to show instead of the default one
   */
  constructor(map, MercatorCoordinate, flight, onState, env = {
    requestFrame: (callback) => requestAnimationFrame(callback),
    cancelFrame: (id) => cancelAnimationFrame(id),
    now: () => performance.now(),
  }, look = {}) {
    this.map = map;
    this.sky = look.sky ?? SKY;
    this.Mercator = MercatorCoordinate;
    this.flight = flight;
    this.onState = onState;
    this.env = env;
    this.ms = 0;
    this.playing = false;
    this.speed = DEFAULT_SPEED;
    /** @type {CameraMode} */
    this.camera = "follow";
    this.moment = momentAt(flight, 0);
    /** @type {number | null} */
    this.frame = null;
    this.lastFrame = 0;
    this.closed = false;
    /** @type {number | undefined} The zoom of the last camera while following, see `setCamera`. */
    this.followZoom = undefined;
    /** @type {number | undefined} The zoom in "free" once MapLibre has clamped the centre, see `setCamera`. */
    this.freeZoom = undefined;

    const first = flight.fixes[0];
    this.origin = MercatorCoordinate.fromLngLat([first.lon, first.lat], 0);
    this.track = ribbon(flight.fixes, (fix) => this.relative(fix.lon, fix.lat, fix.shown));
    // One layer for the whole replay: it is added again after a style change.
    this.layer = new FlightLayer(this.origin, this.track);

    this.before = { pitch: map.getPitch(), maxPitch: map.getMaxPitch(), sky: map.getSky?.() };
    this.onStyle = () => {
      this.install();
      // A new style drops the terrain, and MapLibre sets the centre's elevation to 0: following
      // puts the camera back at the glider's height (at rest nothing else would).
      if (this.camera === "follow") this.show(true);
    };
    this.onDrag = (/** @type {any} */ event) => {
      // A pinch or a two-finger rotation fires dragstart too: the glider stays in the middle.
      if ((event?.originalEvent?.touches?.length ?? 0) > 1) return;
      if (this.camera === "follow") this.setCamera("free");
    };
    /** @type {number} Fingers on the map, see `show`. */
    this.touches = 0;
    this.onTouch = (/** @type {any} */ event) => {
      this.touches = event?.originalEvent?.touches?.length ?? 0;
    };
    this.onSettled = () => {
      map.off("moveend", this.onSettled);
      this.freeZoom = map.getZoom();
    };
    /** @type {CameraHook} */
    this.hook = (next) => {
      this.followZoom = next.zoom;
      return {
        // A LngLat of the map's own class: MapLibre is not imported here.
        center: new (/** @type {any} */ (next.center).constructor)(this.moment.lon, this.moment.lat),
        elevation: this.moment.shown,
      };
    };

    try {
      map.setMaxPitch(MAX_PITCH);
      // Before the first install: while a style still loads, that one does nothing.
      map.on("style.load", this.onStyle);
      this.install();
      map.on("dragstart", this.onDrag);
      for (const name of TOUCH_EVENTS) map.on(name, this.onTouch);
      map.setCenterClampedToGround(false);
      this.setHook(this.hook);
      map.jumpTo({ center: [first.lon, first.lat], elevation: this.moment.shown, zoom: START_ZOOM, pitch: START_PITCH });
    } catch (error) {
      // A part that fails (a shader that does not compile, say) leaves nothing on the map.
      this.close();
      throw error;
    }
    this.report();
  }

  /** @returns {ReplayState} */
  get state() {
    return {
      ms: this.ms,
      durationMs: this.flight.durationMs,
      playing: this.playing,
      speed: this.speed,
      camera: this.camera,
      aligned: this.flight.aligned,
      moment: this.moment,
    };
  }

  play() {
    if (this.closed || this.playing) return;
    if (this.ms >= this.flight.durationMs) this.moveTo(0);
    this.playing = true;
    this.lastFrame = this.env.now();
    this.frame = this.env.requestFrame(this.tick);
    this.report();
  }

  pause() {
    if (this.closed) return;
    this.stopLoop();
    this.report();
  }

  toggle() {
    if (this.playing) this.pause();
    else this.play();
  }

  /** @param {number} ms since the first fix */
  seek(ms) {
    if (this.closed) return;
    this.moveTo(ms);
    this.report();
  }

  /** @param {number} seconds forward, or back if negative */
  step(seconds) {
    this.seek(this.ms + seconds * 1000);
  }

  /** @param {number} speed one of SPEEDS, anything else is ignored */
  setSpeed(speed) {
    if (this.closed || !SPEEDS.includes(speed)) return;
    this.speed = speed;
    this.report();
  }

  /**
   * "Free" clamps the centre to the ground, and MapLibre changes the zoom to keep the camera where
   * it is: not at once, but where a gesture or an animation with `freezeElevation` ends. So the
   * zoom in "free" is taken once that has happened: after the first `moveend` of the drag that
   * switched, or, at rest, after an empty animation that makes MapLibre do it at once (else the
   * user's first zoom in "free" would carry it). Back in "follow" the zoom is the last one there
   * plus what the user zoomed in "free" since.
   * @param {CameraMode} camera
   */
  setCamera(camera) {
    if (this.closed) return;
    const { map } = this;
    const from = this.camera;
    this.camera = camera;
    map.off("moveend", this.onSettled);
    if (camera === "follow") {
      map.setCenterClampedToGround(false);
      this.setHook(this.hook);
      const zoomed = this.freeZoom === undefined || from !== "free" ? 0 : map.getZoom() - this.freeZoom;
      this.freeZoom = undefined;
      // At once, even while the map still moves: the user asked for it.
      this.show(true, this.followZoom === undefined ? undefined : this.followZoom + zoomed);
    } else {
      this.setHook(null);
      map.setCenterClampedToGround(true);
      if (from === "follow") {
        this.freeZoom = undefined;
        if (!map.isMoving()) map.easeTo({ duration: 0, freezeElevation: true });
        if (map.isMoving()) map.on("moveend", this.onSettled);
        else this.freeZoom = map.getZoom();
      }
      this.show();
    }
    this.report();
  }

  /** Leaves the map as it was before; a second call does nothing. */
  close() {
    if (this.closed) return;
    this.closed = true;
    const { map, before } = this;
    this.stopLoop();
    map.off("style.load", this.onStyle);
    map.off("dragstart", this.onDrag);
    for (const name of TOUCH_EVENTS) map.off(name, this.onTouch);
    map.off("moveend", this.onSettled);
    // The camera first: it can be set while a new style loads, the style's parts cannot.
    this.setHook(null);
    map.setCenterClampedToGround(true);
    map.jumpTo({ pitch: before.pitch });
    map.setMaxPitch(before.maxPitch);
    if (!map.getStyle()) {
      // A style still loading has none of the replay's parts; the old one is gone with its layer.
      this.layer.release();
      return;
    }
    if (map.getLayer(LAYER)) map.removeLayer(LAYER);
    else this.layer.release();
    if (map.getSource(SOURCE)) {
      map.setTerrain(null);
      map.removeSource(SOURCE);
    }
    map.setSky(before.sky);
  }

  /** One played frame; times come from `env.now` so tests can set the clock. */
  tick = () => {
    this.frame = null;
    const now = this.env.now();
    // A stalled frame (window hidden, a slow load) does not jump the flight on.
    const elapsed = Math.min(MAX_FRAME_MS, now - this.lastFrame);
    this.lastFrame = now;
    this.moveTo(this.ms + elapsed * this.speed);
    if (this.ms >= this.flight.durationMs) this.playing = false;
    else this.frame = this.env.requestFrame(this.tick);
    this.report();
  };

  report() {
    this.onState(this.state);
  }

  stopLoop() {
    if (this.frame != null) this.env.cancelFrame(this.frame);
    this.frame = null;
    this.playing = false;
  }

  /** @param {number} ms */
  moveTo(ms) {
    const clamped = Math.min(this.flight.durationMs, Math.max(0, Number.isFinite(ms) ? ms : 0));
    this.ms = clamped;
    this.moment = momentAt(this.flight, clamped);
    this.show();
  }

  /** Hands the moment to the layer. */
  updateLayer() {
    const { layer, moment } = this;
    layer.nowS = this.ms / 1000;
    layer.glider.set(this.relative(moment.lon, moment.lat, moment.shown));
    // `agl` is the height above the ground below (0 where the point was lifted onto it).
    const ground = moment.agl == null ? 0 : moment.shown - moment.agl;
    layer.plumbBottom = this.relative(moment.lon, moment.lat, ground)[2];
  }

  /**
   * Updates the layer and, when following at rest, moves the camera along.
   * Each such jumpTo fires `movestart`, which closes the map's menus and popups: accepted.
   * @param {boolean} [now] jump even while the map moves
   * @param {number} [zoom] a zoom to go to as well
   */
  show(now = false, zoom = undefined) {
    const { moment, map } = this;
    this.updateLayer();
    // While a gesture or its easing runs, the camera hook keeps the glider in the centre;
    // a jumpTo then would cut the movement off. A finger on the map counts too: MapLibre's
    // jumpTo resets every gesture handler, and a pinch or a two-finger rotation only makes the
    // map move once past its threshold, so jumping every frame would wipe it out before that.
    if (this.camera === "follow" && (now || (!map.isMoving() && this.touches === 0))) {
      const at = { center: /** @type {[number, number]} */ ([moment.lon, moment.lat]), elevation: moment.shown };
      map.jumpTo(zoom === undefined ? at : { ...at, zoom });
    }
    map.triggerRepaint();
  }

  /** Terrain, sky and the layer; again after every change of the base style. */
  install() {
    const { map } = this;
    // A style still loading takes nothing; its `style.load` installs again.
    const style = map.getStyle();
    if (!style) return;
    const dem = style.sources["dem"];
    if (dem) {
      // A source of its own, as MapLibre advises: terrain and hillshade ask for different tiles.
      if (!map.getSource(SOURCE)) map.addSource(SOURCE, { ...dem });
      map.setTerrain({ source: SOURCE, exaggeration: 1 });
    }
    map.setSky(this.sky);
    if (!map.getLayer(LAYER)) {
      map.addLayer(this.layer);
      this.updateLayer();
    }
    map.triggerRepaint();
  }

  /** @param {CameraHook | null} hook */
  setHook(hook) {
    const { map } = this;
    if (map.setTransformCameraUpdate) map.setTransformCameraUpdate(hook);
    else map.transformCameraUpdate = hook;
  }

  /** @param {number} lon @param {number} lat @param {number} altitude @returns {[number, number, number]} */
  relative(lon, lat, altitude) {
    const at = this.Mercator.fromLngLat([lon, lat], altitude);
    return [at.x - this.origin.x, at.y - this.origin.y, at.z];
  }
}
