/**
 * The self-test of "Nachrichten" (`OUTDOOR_SELFTEST_MESSAGES=1`): Base starts
 * a test server of its own with the accounts Anna, Ben and Carla (see
 * `selftest.rs`). Base signs in as Anna; the second device (an app of the kind
 * Trail, driven through `selftest_peer`) signs in as Ben and writes back.
 * Everything in Base is done with real mouse and keyboard events. The report
 * holds only `true`, an error code or the names of what did not hold per step,
 * and a few numbers: no address, code or password. What is about attachments
 * stands in `messages-selftest-attachments.ts`, about the live position in
 * `messages-selftest-live.ts`.
 */
import { invoke } from "@tauri-apps/api/core";
import { isPermissionGranted } from "@tauri-apps/plugin-notification";
import { api } from "./api";
import {
  clickElement,
  errorCode,
  openConnections,
  openView,
  sleep,
  text,
  until,
  untilCore,
  windowPng,
} from "./diagnostics";
import { t } from "./i18n";
import type { MapView } from "./map";
import { attachmentSteps } from "./messages-selftest-attachments";
import { beforeLiveAtStart, liveAtStart, liveSteps } from "./messages-selftest-live";
import { $, all, newPassword, peer, peerMessages, peerSend, pressEnter, serverUser, typeInto } from "./messages-selftest-tools";
import type { MessagesView } from "./messages-view";

interface TestAccount {
  login: string;
  name: string;
  code: string;
}

export interface MessagesSelftestSetup {
  address: string;
  /** Anna (Base), Ben (the second device) and Carla (locked out for a while). */
  accounts: TestAccount[];
  /** A HEIC picture to send, instead of one chosen in the dialog. */
  picture: string;
  shot: string;
}

/** The report and Ben's id while the page is loaded anew. */
const KEPT_KEY = "selftest-messages";

/** Who is signed in, as the account entry at the foot of the rail says; empty while it is hidden. */
const menuName = () => ($("rail-account").hidden ? "" : ($("rail-account").querySelector(".rail-label")?.textContent ?? ""));
const gateShown = () => !$("account-gate").hidden;
/** The counter on the rail button, "" while it is hidden. */
const railCount = () => {
  const badge = $("rail-messages").querySelector<HTMLElement>(".badge");
  return badge && !badge.hidden ? (badge.textContent ?? "") : "";
};
const items = () => all("#messages-thread [data-message]");
const mine = () => items().filter((item) => item.classList.contains("mine"));
const theirs = () => items().filter((item) => item.classList.contains("theirs"));
const bubble = (item: HTMLElement) => item.querySelector<HTMLElement>(".messages-bubble")!;
const itemWith = (text: string) => items().find((item) => bubble(item).textContent === text) ?? null;
const chatRow = (peerId: string) =>
  document.querySelector<HTMLElement>(`#messages-chats [data-chat="${CSS.escape(peerId)}"]`);
const chatBadge = (peerId: string) => {
  const badge = chatRow(peerId)?.querySelector<HTMLElement>(".badge");
  return badge?.textContent ?? "";
};
/** The rows of the list: whom, with the counter. */
const listState = () =>
  all("#messages-chats [data-chat]")
    .map((row) => `${row.dataset.chat}:${row.querySelector(".badge")?.textContent ?? ""}`)
    .join(",");
const errorShown = () => $("message").className === "error" && text("message") !== "";
const input = () => $<HTMLTextAreaElement>("messages-input");
const sendButton = () => $<HTMLButtonElement>("messages-send");

/** The map is in sight with its canvas as large as its box. */
function mapInFull(view: MapView): boolean {
  const box = view.map.getContainer().getBoundingClientRect();
  const canvas = view.map.getCanvas().getBoundingClientRect();
  return (
    !$("map-wrap").hidden &&
    box.width > 100 &&
    box.height > 100 &&
    Math.abs(canvas.width - box.width) < 2 &&
    Math.abs(canvas.height - box.height) < 2
  );
}

export async function messagesSelfTest(
  view: MapView,
  messagesView: MessagesView,
  setup: MessagesSelftestSetup,
  shot: boolean,
): Promise<void> {
  const kept = sessionStorage.getItem(KEPT_KEY);
  sessionStorage.removeItem(KEPT_KEY);
  const { report, ben: keptBen } = (kept === null ? { report: { steps: {} }, ben: "" } : JSON.parse(kept)) as {
    report: Record<string, unknown>;
    ben: string;
  };
  const steps = report.steps as Record<string, unknown>;
  const run = async (name: string, check: () => Promise<unknown>) => {
    try {
      steps[name] = await check();
    } catch (e) {
      steps[name] = errorCode(e);
    }
  };
  const allGood = () => Object.values(steps).every((value) => value === true) && report.map_before === true;
  if (kept !== null) {
    await run("live_at_start", () => liveAtStart(keptBen));
    report.ok = allGood();
    await api.probeReport(report);
    return;
  }
  const [anna, ben, carla] = setup.accounts as [TestAccount, TestAccount, TestAccount];
  const annaPassword = newPassword();
  const benPassword = newPassword();
  // The ids of the accounts, as the page and the second device know them.
  let annaId = "";
  let benId = "";
  let carlaId = "";
  const openAccount = async () => {
    clickElement($("rail-account"));
    await until("section konto", () => !$("view-account").hidden);
  };
  const lock = async () => {
    await openAccount();
    clickElement($("account-lock"));
    await until("sign-in page", gateShown, 20_000);
  };
  /** On the sign-in page: opens an account that was open here before. */
  const unlockAs = async (account: TestAccount, password: string) => {
    clickElement(all("#account-picks .account-pick").find((one) => one.textContent === account.name)!);
    typeInto($<HTMLInputElement>("account-password"), password);
    pressEnter($("account-password"));
    await until(`signed in as ${account.login}`, () => !gateShown() && menuName() === account.name, 20_000);
  };
  /** Opens "Neue Nachricht" and picks the contact named `name`; answers its id. */
  const pickContact = async (name: string) => {
    if ($("messages-pick").hidden) clickElement($("messages-new"));
    const row = () =>
      all("#messages-contacts [data-contact]").find((one) => one.querySelector(".zg-list-title")?.textContent === name);
    await until(`contact ${name}`, () => row() !== undefined, 20_000);
    const found = row()!;
    clickElement(found);
    await until("conversation open", () => !$("messages-open").hidden && text("messages-name") === name);
    return found.dataset.contact!;
  };
  /** Sends what is in the field with Enter; waits for its entry. */
  const enter = async () => {
    const before = mine().length;
    pressEnter(input());
    await until("own message shown", () => mine().length === before + 1, 10_000);
    return mine()[mine().length - 1]!;
  };
  /** Types `value` into the field and sends it with Enter. */
  const send = async (value: string) => {
    typeInto(input(), value);
    return enter();
  };
  /** The current entry of message `id`: the thread is drawn anew on every refresh. */
  const entry = (id: string) => document.querySelector<HTMLElement>(`#messages-thread [data-message="${CSS.escape(id)}"]`);
  const sent = (item: HTMLElement) => {
    const id = item.dataset.message!;
    return until("message sent", () => entry(id)?.dataset.state === "sent", 30_000);
  };
  let png: number[] = [];
  try {
    await run("signed_in", async () => {
      // The second device redeems Ben's invitation; Base Anna's.
      await peer({ op: "redeem", address: setup.address, code: ben.code, password: benPassword });
      await openConnections();
      await until("server overview", () => !$<HTMLButtonElement>("publish-check").disabled);
      typeInto($<HTMLInputElement>("publish-address"), setup.address);
      clickElement($("publish-check"));
      await until("links to sign in", () => !$("account-first").hidden, 20_000);
      clickElement($("account-first-invite"));
      await until("invitation form", () => gateShown() && !$("account-invite-form").hidden);
      typeInto($<HTMLInputElement>("account-invite-code"), anna.code);
      typeInto($<HTMLInputElement>("account-invite-password"), annaPassword);
      typeInto($<HTMLInputElement>("account-invite-repeat"), annaPassword);
      clickElement($("account-invite-submit"));
      await until("signed in", () => !gateShown() && menuName() === anna.name, 20_000);
      const contacts = async () => (await peer<{ contacts: { id: string; name: string }[] }>({ op: "contacts" })).contacts;
      await untilCore("peer knows anna", async () => (await contacts()).some((one) => one.name === anna.name), 20_000);
      annaId = (await contacts()).find((one) => one.name === anna.name)!.id;
      return true;
    });

    // Before "Nachrichten": the map in full, to compare with when it comes back.
    await openView("plan");
    await until("map in full", () => mapInFull(view));
    report.map_before = mapInFull(view);

    await run("empty_then_contacts", async () => {
      await openView("messages");
      const mapHidden = $("map-wrap").hidden && !$("messages-pane").hidden;
      await until("empty text", () => !$("messages-empty").hidden && text("messages-empty") === t("messages.empty"), 20_000);
      clickElement($("messages-new"));
      await until("picker", () => !$("messages-pick").hidden);
      const names = () =>
        all("#messages-contacts [data-contact]").map((row) => row.querySelector(".zg-list-title")?.textContent ?? "");
      await until("ben offered", () => names().includes(ben.name), 20_000);
      return mapHidden && names().join(",") === `${ben.name},${carla.name}` && !names().includes(anna.name);
    });

    // (b) A contact without a conversation opens an empty one, without an error.
    await run("first_message_pending_then_sent", async () => {
      benId = await pickContact(ben.name);
      const empty = items().length === 0 && !errorShown() && $("messages-pick").hidden;
      // The field takes the focus once the conversation is read.
      await until("field focused", () => document.activeElement === input(), 3000);
      const focused = document.activeElement === input();
      const hint = text("messages-hint") === t("messages.keys");
      // Every state the entry ever shows.
      const seen: string[] = [];
      const watch = new MutationObserver(() => {
        for (const item of mine()) {
          const state = item.dataset.state ?? "";
          if (seen[seen.length - 1] !== state) seen.push(state);
        }
      });
      watch.observe($("messages-thread"), { subtree: true, childList: true, attributes: true });
      try {
        const item = await send("Hallo");
        const id = item.dataset.message!;
        await sent(item);
        report.first_states = seen.join(">");
        const cleared = input().value === "" && sendButton().disabled;
        await untilCore(
          "peer has hallo",
          async () => (await peerMessages(annaId)).some((one) => one.text === "Hallo" && !one.from_me),
          20_000,
        );
        const listed = chatRow(benId) !== null && entry(id) !== null;
        return empty && focused && hint && cleared && listed && seen[0] === "pending" && seen.includes("sent");
      } finally {
        watch.disconnect();
      }
    });

    // (a) Back to an area with the map: it is there in full. Then the watcher brings
    // an answer within 5 s, counted on the rail although another area is open.
    await run("answer_counted_then_read", async () => {
      await openView("plan");
      await until("map back in full", () => mapInFull(view), 5000);
      const mapBack = mapInFull(view) && $("messages-pane").hidden === true;
      const start = performance.now();
      await peerSend(annaId, "Antwort von Ben");
      await until("counter 1", () => railCount() === "1", 5000);
      report.answer_ms = Math.round(performance.now() - start);
      await openView("messages");
      // Still the open conversation: the answer is in sight.
      await until("answer shown", () => itemWith("Antwort von Ben")?.classList.contains("theirs") === true);
      // It counts as read only while the window is in front; another window may have taken it.
      await invoke("selftest_focus");
      await until("window in front", () => document.hasFocus(), 3000);
      await until("counter gone", () => railCount() === "" && chatBadge(benId) === "", 10_000);
      return mapBack;
    });

    await run("shift_enter_and_markup", async () => {
      const before = items().length;
      typeInto(input(), "Zeile eins");
      const taken = pressEnter(input(), true);
      // A key of a script inserts nothing: the browser's line break, as it would follow.
      if (!taken) document.execCommand("insertLineBreak");
      document.execCommand("insertText", false, "Zeile zwei");
      await sleep(500);
      const notSent = items().length === before && input().value === "Zeile eins\nZeile zwei";
      const lines = await enter();
      // Both lines show, one under the other.
      const oneLine = bubble(itemWith("Hallo")!).getBoundingClientRect().height;
      const twoLines = bubble(lines).getBoundingClientRect().height > oneLine * 1.5;
      const markup = await send("<b>x</b>");
      const asText = bubble(markup).textContent === "<b>x</b>" && bubble(markup).children.length === 0;
      await sent(markup);
      return !taken && notSent && bubble(lines).textContent === "Zeile eins\nZeile zwei" && twoLines && asText;
    });

    await run("empty_field_cannot_send", async () => {
      typeInto(input(), "");
      const empty = sendButton().disabled;
      typeInto(input(), "   \n  ");
      const blank = sendButton().disabled;
      const before = items().length;
      clickElement(sendButton());
      pressEnter(input());
      await sleep(500);
      typeInto(input(), "a");
      const some = !sendButton().disabled;
      typeInto(input(), "");
      return empty && blank && some && sendButton().disabled && items().length === before;
    });

    await run("scroll_kept_when_one_arrives", async () => {
      const count = theirs().length;
      for (let n = 1; n <= 30; n++) await peerSend(annaId, `Nachricht ${n} von Ben`);
      await until("30 arrived", () => theirs().length === count + 30, 30_000);
      const box = $("messages-thread");
      // At the end, the new ones are in sight.
      const atEnd = box.scrollHeight - box.scrollTop - box.clientHeight < 24;
      box.scrollTop = 200;
      box.dispatchEvent(new Event("scroll"));
      await sleep(200);
      const kept = box.scrollTop;
      await peerSend(annaId, "Neu beim Lesen");
      await until("arrived", () => itemWith("Neu beim Lesen") !== null, 15_000);
      const stays = Math.abs(box.scrollTop - kept) < 2 && kept > 0;
      report.scroll = { kept, now: Math.round(box.scrollTop) };
      return atEnd && stays;
    });

    await run("delete_own_here_only", async () => {
      const hallo = itemWith("Hallo")!;
      const id = hallo.dataset.message!;
      let asked = "";
      messagesView.autoConfirm = (question) => {
        asked = question;
        return true;
      };
      try {
        clickElement(hallo.querySelector<HTMLElement>('[data-action="delete"]')!);
        await until("hallo gone", () => entry(id) === null, 10_000);
      } finally {
        messagesView.autoConfirm = null;
      }
      // The deletion goes to the server with the next round (3 s after a change).
      await sleep(6000);
      const stillAtPeer = (await peerMessages(annaId)).some((one) => one.text === "Hallo");
      return asked === t("messages.delete.confirm") && stillAtPeer && entry(id) === null;
    });

    await run("failed_then_retried", async () => {
      await serverUser(carla.login, false);
      carlaId = await pickContact(carla.name);
      const item = await send("Hallo Carla");
      const id = item.dataset.message!;
      await until("failed", () => entry(id)?.dataset.state === "failed", 30_000);
      const failed = entry(id)!;
      const reason = failed.querySelector(".messages-meta")?.textContent ?? "";
      const said = reason === `${t("messages.failed")} · ${t("messages.failed.noRecipient")}`;
      const offers =
        failed.querySelector('[data-action="retry"]')?.textContent === t("messages.retry") &&
        failed.querySelector('[data-action="delete"]')?.textContent === t("messages.remove");
      await serverUser(carla.login, true);
      // Drawn anew meanwhile perhaps: the button as it is now.
      clickElement(entry(id)!.querySelector<HTMLElement>('[data-action="retry"]')!);
      await until("sent after retry", () => entry(id)?.dataset.state === "sent", 30_000);
      return said && offers && chatRow(carlaId) !== null;
    });

    let peerCount = 0;
    await run("clear_here_only", async () => {
      clickElement(chatRow(benId)!);
      await until("ben open", () => text("messages-name") === ben.name && itemWith("Neu beim Lesen") !== null);
      // A conversation opens at its end.
      const box = $("messages-thread");
      await until("at the end", () => box.scrollHeight - box.scrollTop - box.clientHeight < 2, 3000);
      if (shot && setup.shot === "thread") {
        await sleep(300);
        png = await windowPng(view);
      }
      peerCount = (await peerMessages(annaId)).length;
      let asked = "";
      messagesView.autoConfirm = (question) => {
        asked = question;
        return true;
      };
      try {
        clickElement($("messages-clear"));
        await until("thread empty", () => items().length === 0, 10_000);
      } finally {
        messagesView.autoConfirm = null;
      }
      await sleep(6000);
      const atPeer = (await peerMessages(annaId)).length;
      return asked === t("messages.clear.confirm") && atPeer === peerCount && items().length === 0;
    });

    await run("other_account_own_counts", async () => {
      await openView("messages");
      const annaList = listState();
      const annaCount = railCount();
      // What the second device of Ben has from Anna, none of it read.
      const fromAnna = (await peerMessages(annaId)).filter((one) => !one.from_me).length;
      await lock();
      clickElement($("account-other"));
      await until("form other account", () => !$("account-other-form").hidden);
      typeInto($<HTMLInputElement>("account-login"), ben.login);
      typeInto($<HTMLInputElement>("account-other-password"), benPassword);
      clickElement($("account-other-submit"));
      await until("signed in as ben", () => !gateShown() && menuName() === ben.name, 20_000);
      await openView("messages");
      const wanted = String(fromAnna);
      await until("ben's counts", () => chatBadge(annaId) === wanted && railCount() === wanted, 30_000);
      const benList = listState();
      const onlyAnna = all("#messages-chats [data-chat]").length === 1;
      // Back to Anna: her list and counter as before.
      await lock();
      await unlockAs(anna, annaPassword);
      await openView("messages");
      await until("anna's list", () => listState() === annaList, 20_000);
      report.lists = { anna: annaList.split(",").length, ben_unread: wanted };
      return onlyAnna && benList !== annaList && railCount() === annaCount && chatRow(carlaId) !== null;
    });

    await attachmentSteps({
      view,
      messagesView,
      run,
      annaId,
      benName: ben.name,
      picture: setup.picture,
      openBen: () => pickContact(ben.name),
      signedOut: gateShown,
      signInAsBen: () => unlockAs(ben, benPassword),
    });

    await liveSteps({
      view,
      messagesView,
      run,
      annaId,
      benId,
      benName: ben.name,
      signedOut: gateShown,
      signInAsAnna: async () => {
        if (!gateShown()) await lock();
        await unlockAs(anna, annaPassword);
      },
      signInAsBen: () => unlockAs(ben, benPassword),
      shot: async (name) => {
        if (shot && setup.shot === name) png = await windowPng(view);
      },
    });

    // Whether the system lets Base show notices; whether one appears is tried by hand (handover, part c).
    // What the brief asks and this test does not drive, and what covers it instead.
    report.not_driven = {
      read_mark_own_second_device: "core test read_marks_travel_between_own_devices",
      system_notification: "by hand, handover (c)",
      file_dialog: "replaced by a fixed path",
      real_mouse_and_keyboard: "events of a script; right button with a real mouse by hand",
    };
    report.notification_permission = await isPermissionGranted().catch(() => "error");
    if (!shot) {
      await run("live_at_start", async () => {
        await beforeLiveAtStart(annaId, benId);
        sessionStorage.setItem(KEPT_KEY, JSON.stringify({ report, ben: benId }));
        location.reload();
        await new Promise(() => {});
      });
      // Only if it did not come to the new load.
    }
    report.ok = allGood();
  } catch (e) {
    report.ok = false;
    report.error = errorCode(e);
  }
  if (shot) {
    api.log("info", JSON.stringify(report));
    await api.snapshotSave(png);
  } else {
    await api.probeReport(report);
  }
}
