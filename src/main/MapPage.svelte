<script lang="ts">
  import { t } from "../lib/i18n";
  import { api, errorText, inTauri } from "../lib/api";
  import type { Config, Snapshot } from "../lib/types";
  import Icon from "../lib/Icon.svelte";
  import MapView from "../lib/map/MapView.svelte";

  let { snapshot, config, save, notify }: {
    snapshot: Snapshot | null;
    config: Config;
    save: () => void;
    notify: (text: string, error?: boolean) => void;
  } = $props();

  async function open() {
    if (!inTauri()) {
      window.open("map.html", "ps2-map");
      return;
    }
    try {
      await api.openMapWindow();
    } catch (e) {
      notify(errorText(e), true);
    }
  }
</script>

<div class="page">
  <header>
    <h1>{t.map.title}</h1>
    <div class="acts">
      <label class="check small"><input type="checkbox" checked={config.ui.map_at_start ?? false} onchange={(e) => { config.ui.map_at_start = e.currentTarget.checked; save(); }} />{t.map.atStart}</label>
      <label class="check small" title={t.map.readScreenHint}><input type="checkbox" checked={config.ui.map_read_screen ?? false} onchange={(e) => { config.ui.map_read_screen = e.currentTarget.checked; save(); }} />{t.map.readScreen}</label>
      <button class="primary" title={t.map.ownWindowHint} onclick={open}><span class="btn-in"><Icon name="monitor" size={15} />{t.map.ownWindow}</span></button>
    </div>
  </header>
  <MapView {snapshot} />
</div>

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: var(--s1);
    height: calc(100vh - 2 * var(--s3));
    min-height: 480px;
  }
  .page > :global(.map) {
    flex: 1;
  }
  header,
  .acts {
    display: flex;
    flex-wrap: wrap;
    gap: var(--s2);
    align-items: center;
    justify-content: space-between;
  }
  h1 {
    margin: 0;
  }
</style>
