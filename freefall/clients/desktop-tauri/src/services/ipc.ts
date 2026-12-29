// Typed IPC client for the Tauri 2 bridge backed by `freefall_desktop`.
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type { BrainStatus } from "../state/store";

export interface AppSnapshot {
  brain_status: BrainStatus;
  brain_note: string | null;
  active_mode: string;
  private_mode: boolean;
  brain_addr: string;
}

export type WireCoreEvent =
  | { kind: "brain_status_changed"; status: BrainStatus; note: string | null }
  | { kind: "task_state_changed"; task_id: number; state: string; note: string | null }
  | { kind: "task_log"; line: string }
  | { kind: "consent_requested"; id: string; title: string; details: string; mode: string }
  | { kind: "consent_resolved"; id: string; approved: boolean }
  | { kind: "task_finished"; ok: boolean; summary: string };

export const getState = () => invoke<AppSnapshot>("get_state");
export const startBrain = (brainAddr?: string) => invoke<void>("start_brain", { brainAddr });
export const stopBrain = () => invoke<void>("stop_brain");
export const submitTask = (prompt: string, mode: string, isPrivate: boolean) =>
  invoke<void>("submit_task", { prompt, mode, private: isPrivate });
export const cancelTask = () => invoke<void>("cancel_task");
export const respondConsent = (id: string, approved: boolean) =>
  invoke<void>("respond_consent", { id, approved });
export const saveSettings = (brainAddr: string, defaultMode: string, privateByDefault: boolean) =>
  invoke<void>("save_settings", { brainAddr, defaultMode, privateByDefault });

export function onCoreEvent(handler: (evt: WireCoreEvent) => void): Promise<UnlistenFn> {
  return listen<WireCoreEvent>("skypilot://event", (e) => handler(e.payload));
}
