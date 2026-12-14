/**
 * What the messages self-test and its part about attachments share: the second
 * device (see `selftest.rs`) and typing like a person.
 */
import { invoke } from "@tauri-apps/api/core";
import type { AttachmentView, PlacePoint } from "./api";

export interface PeerMessage {
  id: string;
  from_me: boolean;
  text: string;
  attachment: AttachmentView | null;
  state: { kind: string };
}

export type PeerRequest =
  | { op: "redeem"; address: string; code: string; password: string }
  | { op: "contacts" }
  | { op: "send_message"; to: string; text: string }
  | { op: "messages"; with: string }
  | { op: "record_tour"; name: string }
  | { op: "save_route"; route: null; name: string; waypoints: { lat: number; lon: number }[] }
  | { op: "send_picture"; to: string; text: string }
  | { op: "send_point"; to: string; point: PlacePoint; text: string }
  | { op: "send_route"; to: string; route: string; text: string }
  | { op: "send_tour"; to: string; tour: string; text: string }
  | { op: "live_start"; to: string; seconds: number | null }
  | { op: "live_fix"; lat: number; lon: number; accuracy_m: number; age_s: number }
  | { op: "live_stop" };

export const peer = <T = null>(request: PeerRequest) => invoke<T>("selftest_peer", { request });
export const peerMessages = async (other: string) =>
  (await peer<{ messages: PeerMessage[] }>({ op: "messages", with: other })).messages;
export const peerSend = (to: string, text: string) => peer<{ id: string }>({ op: "send_message", to, text });
/** Locks an account of the test server out, or lets it in again. */
export const serverUser = (login: string, enabled: boolean) => invoke<void>("selftest_server_user", { login, enabled });

export const $ = <T extends HTMLElement = HTMLElement>(id: string) => document.getElementById(id) as T;
export const all = (selector: string) => [...document.querySelectorAll<HTMLElement>(selector)];

/** A password nobody knows: never part of the code or the report. */
export function newPassword(): string {
  const bytes = crypto.getRandomValues(new Uint8Array(12));
  return `Pw-${Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("")}`;
}

/** Types like a person: into the focused field, replacing what is in it, as one input. */
export function typeInto(input: HTMLInputElement | HTMLTextAreaElement, value: string): void {
  input.focus();
  input.select();
  document.execCommand(value === "" ? "delete" : "insertText", false, value);
}

/** Presses Enter (with Shift if asked) in `target`; whether the page took the key. */
export function pressEnter(target: HTMLElement, shiftKey = false): boolean {
  target.focus();
  const init = { key: "Enter", code: "Enter", shiftKey, bubbles: true, cancelable: true };
  const taken = !target.dispatchEvent(new KeyboardEvent("keydown", init));
  target.dispatchEvent(new KeyboardEvent("keyup", init));
  return taken;
}
