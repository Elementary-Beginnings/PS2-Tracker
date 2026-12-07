// Weapon pictures for the kill symbol (Census, loaded by the backend and
// cached there; here only the data URLs). Asked one after the other and only
// once per weapon, so a busy kill feed never floods Census or blocks the UI.
import { writable } from "svelte/store";
import { api, inTauri } from "./api";

/** item ID → data URL; null = no picture (the own symbol stays). */
export const weaponIcons = writable<Record<number, string | null>>({});

const asked = new Set<number>();
const queue: number[] = [];
let running = false;

async function pump() {
  if (running) return;
  running = true;
  while (queue.length) {
    const id = queue.shift()!;
    let url: string | null = null;
    try {
      url = await api.weaponIcon(id);
    } catch {
      url = null;
    }
    weaponIcons.update((m) => ({ ...m, [id]: url }));
  }
  running = false;
}

/** Asks for the picture of a weapon once (nothing outside the app). */
export function loadWeaponIcon(id: number | null | undefined) {
  if (!id || asked.has(id) || !inTauri()) return;
  asked.add(id);
  queue.push(id);
  void pump();
}

/** Kinds of feed rows whose symbol is the weapon. */
export const WEAPON_KINDS = new Set(["kill", "vehicle_kill"]);

/** The own line symbol of a feed row (the picture replaces it when loaded). */
export function feedSymbol(kind: string): "weapon" | "skull" | "vehicle" | "teamkill" {
  if (kind === "kill") return "weapon";
  // own teamkill and killed by the own team: their own symbol, not only a colour
  if (kind === "teamkill" || kind === "teamkilled") return "teamkill";
  if (kind === "vehicle_kill" || kind === "vehicle_lost") return "vehicle";
  return "skull";
}
