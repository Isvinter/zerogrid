import test from "node:test";
import assert from "node:assert/strict";
import { clampSidebar, parseSidebar, regionRow, sidebarKeyWish } from "../src/ui-logic.ts";

test("clampSidebar", () => {
  assert.equal(clampSidebar(340, 1600), 340);
  assert.equal(clampSidebar(100, 1600), 280);
  assert.equal(clampSidebar(900, 1600), 800);
  assert.equal(clampSidebar(400, 500), 280);
  assert.equal(clampSidebar(NaN, 1600), 340);
  assert.equal(clampSidebar(412.6, 1600), 413);
  assert.equal(clampSidebar(400, NaN), 280);
  assert.equal(clampSidebar(400, 0), 280);
});

test("parseSidebar", () => {
  assert.equal(parseSidebar(null), 340);
  assert.equal(parseSidebar(""), 340);
  assert.equal(parseSidebar("abc"), 340);
  assert.equal(parseSidebar("-5"), 340);
  assert.equal(parseSidebar("99999"), 99999);
  assert.equal(parseSidebar("412"), 412);
});

test("sidebarKeyWish", () => {
  // Home: the default as the wish, also in a window too narrow to show it.
  assert.equal(sidebarKeyWish("Home", 280, 16), 340);
  // The arrows move from the width shown; the wish may be wider than this window allows.
  assert.equal(sidebarKeyWish("ArrowRight", 300, 16), 316);
  assert.equal(sidebarKeyWish("ArrowLeft", 300, 16), 284);
  assert.equal(sidebarKeyWish("ArrowRight", 300.4, 16), 316);
  // Never below the minimum.
  assert.equal(sidebarKeyWish("ArrowLeft", 280, 16), 280);
  // Other keys are not the grip's.
  assert.equal(sidebarKeyWish("ArrowUp", 300, 16), null);
  assert.equal(sidebarKeyWish("Enter", 300, 16), null);
  // A window too narrow: the wish is kept, the width shown is clamped, and it comes back when the window grows.
  const wish = sidebarKeyWish("Home", 280, 16);
  assert.equal(clampSidebar(wish, 560), 280);
  assert.equal(clampSidebar(wish, 1600), 340);
});

const base = {
  state: "installed",
  enabled: true,
  buildable: false,
  hasFiles: true,
  building: false,
  server: "current",
};
const row = (o) => regionRow({ ...base, ...o });

test("regionRow table", () => {
  assert.deepEqual(row({ building: true, state: "not_built", server: "none" }), {
    mark: null, inRow: "cancel_build", primary: null, actions: [], menu: [],
  });
  assert.deepEqual(row({ state: "downloading", server: "none" }), {
    mark: null, inRow: "cancel_download", primary: null, actions: [], menu: [],
  });
  assert.deepEqual(row({ state: "not_built", server: "none" }), {
    mark: "not_built", inRow: null, primary: "build", actions: [], menu: ["delete"],
  });
  assert.deepEqual(row({ state: "available", server: "none" }), {
    mark: "available", inRow: null, primary: "download", actions: [], menu: [],
  });
  assert.deepEqual(row({ server: "busy" }), {
    mark: null, inRow: "cancel_publish", primary: "show", actions: [], menu: ["hide"],
  });
  assert.deepEqual(row({ enabled: false, server: "busy" }).menu, ["unhide"]);
  assert.deepEqual(row({ buildable: true, server: "server_older" }), {
    mark: "server_older", inRow: null, primary: "show",
    actions: ["publish_update", "rebuild"], menu: ["hide", "delete"],
  });
  assert.deepEqual(row({}), {
    mark: "on_server", inRow: null, primary: "show", actions: [],
    menu: ["hide", "unpublish", "delete"],
  });
  assert.deepEqual(row({ state: "update_available", server: "not_published", buildable: true }), {
    mark: "update_available", inRow: null, primary: "update",
    actions: ["show", "publish"], menu: ["rebuild", "hide", "delete"],
  });
});

test("regionRow update_available while published", () => {
  assert.deepEqual(row({ state: "update_available", server: "busy", buildable: true }), {
    mark: "update_available", inRow: "cancel_publish", primary: "show", actions: [], menu: ["hide"],
  });
});

test("regionRow special cases", () => {
  const u = row({ state: "update_available", server: "not_published", buildable: true });
  assert.equal(u.menu[0], "rebuild");
  assert.equal(row({}).mark, "on_server");
  assert.ok(row({}).menu.includes("unpublish"));
  const h = row({ enabled: false, server: "server_older" });
  assert.equal(h.mark, "hidden");
  assert.equal(h.menu[0], "unhide");
  assert.deepEqual(row({ hasFiles: false, server: "not_published" }).actions, []);
  const b = row({ building: true, enabled: false, state: "installed" });
  assert.equal(b.mark, "hidden");
  assert.equal(b.inRow, "cancel_build");
  assert.equal(b.primary, null);
});

test("regionRow invariants over all inputs", () => {
  const states = ["not_built", "available", "downloading", "installed", "update_available"];
  const servers = ["none", "unknown", "not_published", "current", "server_older", "server_newer", "busy"];
  for (const state of states)
    for (const server of servers)
      for (const bits of [...Array(32).keys()]) {
        const v = regionRow({
          state, server,
          enabled: !!(bits & 1), buildable: !!(bits & 2), hasFiles: !!(bits & 4),
          building: !!(bits & 8),
        });
        const all = [v.inRow, v.primary, ...v.actions, ...v.menu].filter(Boolean);
        assert.ok(v.actions.length <= 2);
        if (server === "busy" && !(bits & 8) && (state === "installed" || state === "update_available")) {
          const banned = ["update", "rebuild", "delete", "publish", "publish_update", "unpublish"];
          for (const x of all) assert.ok(!banned.includes(x), JSON.stringify([state, bits, v]));
        }
        assert.ok(!v.actions.includes("delete"));
        assert.notEqual(v.primary, "delete");
        assert.equal(new Set(all).size, all.length, JSON.stringify([state, server, bits, v]));
      }
});
