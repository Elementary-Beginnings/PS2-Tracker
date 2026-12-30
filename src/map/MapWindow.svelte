<script lang="ts">
  import { onMount } from "svelte";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import { t } from "../lib/i18n";
  import { api, inTauri, on } from "../lib/api";
  import type { Config, Snapshot } from "../lib/types";
  import { demoConfig, demoSnapshot } from "../lib/demo";
  import { applyAccent } from "../lib/theme";
  import Icon from "../lib/Icon.svelte";
  import MapView from "../lib/map/MapView.svelte";

  let config = $state<Config | null>(null);
  let snapshot = $state<Snapshot | null>(null);
  let onTop = $state(false);
  let full = $state(false);

  $effect(() => {
    const theme = config?.ui.theme ?? "dark";
    const own = config?.character.find((c) => c.enabled && c.id)?.faction_id ?? null;
    document.documentElement.dataset.theme = theme;
    applyAccent(config?.ui.accent ?? "faction", config?.ui.accent_custom ?? "", snapshot?.faction_id ?? own, theme);
  });

  onMount(() => {
    if (!inTauri()) {
      const p = new URLSearchParams(location.search);
      config = demoConfig(p);
      snapshot = p.get("empty") ? null : demoSnapshot(p);
      return;
    }
    const load = async () => (config = await api.getConfig());
    load().catch(() => {});
    api.getSnapshot().then((s) => (snapshot = s)).catch(() => {});
    const un = [on<Snapshot | null>("snapshot", (s) => (snapshot = s)), on("config-changed", () => void load().catch(() => {}))];
    return () => un.forEach((p) => p.then((f) => f()));
  });

  async function toggleTop() {
    if (inTauri()) await getCurrentWindow().setAlwaysOnTop(!onTop);
    onTop = !onTop;
  }
  async function toggleFull() {
    if (!inTauri()) return;
    const win = getCurrentWindow();
    full = !(await win.isFullscreen());
    await win.setFullscreen(full);
  }
  function key(e: KeyboardEvent) {
    if (e.key === "F11" || (e.key === "Escape" && full)) {
      e.preventDefault();
      toggleFull();
    }
  }
</script>

<svelte:window onkeydown={key} />

<main>
  <h1 class="sr">{t.map.title}</h1>
  <MapView {snapshot}>
    {#snippet actions()}
      <button class={["tg", { on: onTop }]} aria-pressed={onTop} onclick={toggleTop}><Icon name="layers" size={15} />{t.map.onTop}</button>
      <button aria-pressed={full} title={t.map.fullHint} onclick={toggleFull}><span class="btn-in"><Icon name="monitor" size={15} />{t.map.full}</span></button>
    {/snippet}
  </MapView>
</main>

<style>
  main {
    height: 100vh;
    padding: var(--s1);
    box-sizing: border-box;
  }
  .tg {
    display: inline-flex;
    gap: 6px;
    align-items: center;
    color: var(--muted);
  }
  .tg.on {
    color: var(--text);
    border-color: var(--accent);
  }
  .sr {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
  }
</style>
