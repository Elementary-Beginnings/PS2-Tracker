<script lang="ts">
  import { t } from "../lib/i18n";
  import { onMount } from "svelte";
  import { open } from "@tauri-apps/plugin-dialog";
  import { api, errorText, inTauri } from "../lib/api";
  import type { Config, CrosshairItem, CrosshairPreview, MonitorInfo } from "../lib/types";
  import { draw, loadImage } from "../lib/crosshair";
  import HotkeyInput from "../lib/HotkeyInput.svelte";
  import GameWindowPicker from "../lib/GameWindowPicker.svelte";
  import HitFeedback from "./HitFeedback.svelte";
  import { demoCrosshairs } from "../lib/demo";

  let {
    config,
    save,
    notify,
  }: { config: Config; save: (c?: Config) => Promise<void>; notify: (t: string, e?: boolean) => void } = $props();

  let items = $state<CrosshairItem[]>([]);
  let monitors = $state<MonitorInfo[]>([]);
  let preview: HTMLCanvasElement | undefined = $state();
  let actual: HTMLCanvasElement | undefined = $state();
  const c = $derived(config.crosshair);
  const current = $derived(items.find((i) => i.file === c.file));
  /** Size range in percent of the reference size (see crosshair.rs). */
  const SIZE_MIN = 25;
  const SIZE_MAX = 600;
  const SIZE_STEP = 5;
  const sizePct = $derived(Math.round((c.size ?? c.scale) * 100));
  let shown = $state<CrosshairPreview | null>(null);

  const others = (mine: string) =>
    [config.overlay.hotkey_toggle, config.overlay.hotkey_edit, config.overlay.hotkey_finish_move, c.hotkey_toggle, c.hotkey_cycle].filter((h, i, a) => a.indexOf(mine) !== i);

  async function load() {
    if (!inTauri()) {
      items = demoCrosshairs();
      return;
    }
    items = await api.crosshairList();
    monitors = await api.monitors();
  }
  onMount(() => {
    load().catch((e) => notify(errorText(e), true));
  });

  // the crosshair as it is drawn at the chosen size (built-ins are drawn
  // again by the backend), shown at its real pixels and magnified
  let previewRun = 0;
  $effect(() => {
    const it = current;
    const size = (c.size ?? c.scale) || 1;
    const look = { opacity: c.opacity, tint: c.tint };
    if (!it || !preview || !actual) return;
    const [big, real] = [preview, actual];
    const run = ++previewRun;
    const get: Promise<CrosshairPreview> = inTauri()
      ? api.crosshairPreview(it.file, size)
      : Promise.resolve({ data_url: it.data_url, width: it.width, height: it.height, scale: Math.max(1, Math.round(size)), builtin: !!it.builtin });
    const t0 = setTimeout(() => {
      get
        .then(async (p) => {
          if (run !== previewRun) return;
          shown = p;
          const img = await loadImage(p.data_url);
          draw(big, img, { scale: p.scale, ...look, zoom: 4 }, 1);
          draw(real, img, { scale: p.scale, ...look });
        })
        .catch((e) => notify(errorText(e), true));
    }, 60);
    return () => clearTimeout(t0);
  });

  function setSize(pct: number, store = true) {
    const v = Math.min(SIZE_MAX, Math.max(SIZE_MIN, Math.round(pct / SIZE_STEP) * SIZE_STEP));
    c.size = v / 100;
    if (store) save();
  }

  async function importPng() {
    const path = await open({ multiple: false, filters: [{ name: "PNG", extensions: ["png"] }] });
    if (typeof path !== "string") return;
    try {
      const name = await api.crosshairImport(path);
      await load();
      c.file = name;
      await save();
    } catch (e) {
      notify(errorText(e), true);
    }
  }

  async function pick(file: string) {
    c.file = file;
    await save();
  }

</script>

<h1>{t.crosshair.title}</h1>
<p class="muted">{t.crosshair.intro}</p>

<div class="grid cols">
  <section class="card grid">
    <h3>{t.crosshair.library}</h3>
    <div class="lib">
      {#each items as it (it.file)}
        <button class={['xh', { sel: it.file === c.file }]} onclick={() => pick(it.file)} title={it.file}>
          <img src={it.data_url} alt={it.file} style:width={`${it.width * 3 <= 120 ? it.width * 3 : 120}px`} />
          <span class="small muted">{it.file.replace(/\.png$/, "")}<br />{t.crosshair.sizeLabel(it.width, it.height)}{#if it.builtin} · {t.crosshair.builtin}{/if}</span>
        </button>
      {/each}
    </div>
    <div class="row">
      <button onclick={importPng} disabled={!inTauri()}>{t.crosshair.importPng}</button>
      <span class="muted small">{t.crosshair.importHint}</span>
    </div>
    <h3>{t.crosshair.preview}</h3>
    <div class="pvs">
      <figure class="pv small-pv">
        <canvas bind:this={actual}></canvas>
        <figcaption class="small muted">{t.crosshair.previewActual}</figcaption>
      </figure>
      <figure class="pv">
        <canvas bind:this={preview}></canvas>
        <figcaption class="small muted">{t.crosshair.previewZoom}</figcaption>
      </figure>
    </div>
    {#if shown}<p class="small muted">{t.crosshair.previewPixels(shown.width * shown.scale, shown.height * shown.scale)}</p>{/if}
  </section>

  <section class="card grid">
    <h3>{t.crosshair.settings}</h3>
    <div class="row">
      <label class="check"><input type="checkbox" bind:checked={c.enabled} onchange={() => save()} /> {t.crosshair.show}</label>
      <button onclick={() => api.crosshairToggle()} disabled={!inTauri()}>{t.crosshair.toggle}</button>
    </div>
    <div class="field">
      <label for="xh-size">{t.crosshair.size}</label>
      <div class="sizerow">
        <button type="button" class="mini" onclick={() => setSize(sizePct - SIZE_STEP)} disabled={sizePct <= SIZE_MIN} aria-label={t.crosshair.sizeSmaller}>−</button>
        <input
          id="xh-size"
          type="range"
          min={SIZE_MIN}
          max={SIZE_MAX}
          step={SIZE_STEP}
          value={sizePct}
          list="xh-size-marks"
          oninput={(e) => setSize(Number(e.currentTarget.value), false)}
          onchange={(e) => setSize(Number(e.currentTarget.value))}
          aria-valuetext={t.crosshair.sizeValue(sizePct)}
        />
        <button type="button" class="mini" onclick={() => setSize(sizePct + SIZE_STEP)} disabled={sizePct >= SIZE_MAX} aria-label={t.crosshair.sizeLarger}>+</button>
        <input
          class="pct"
          type="number"
          min={SIZE_MIN}
          max={SIZE_MAX}
          step={SIZE_STEP}
          value={sizePct}
          aria-label={t.crosshair.size}
          onchange={(e) => setSize(Number(e.currentTarget.value))}
        /><span class="muted">%</span>
        <button type="button" class="mini" onclick={() => setSize(100)} disabled={sizePct === 100}>{t.crosshair.sizeReset}</button>
      </div>
      <datalist id="xh-size-marks">
        {#each [25, 50, 75, 100, 150, 200, 300, 400, 600] as m (m)}<option value={m}></option>{/each}
      </datalist>
      <span class="small muted">{shown && !shown.builtin ? t.crosshair.sizeCustomHint(shown.scale) : t.crosshair.sizeBuiltinHint}</span>
    </div>
    <label class="field">{t.crosshair.opacity(Math.round(c.opacity * 100))}
      <input type="range" min="0.1" max="1" step="0.05" bind:value={c.opacity} onchange={() => save()} />
    </label>
    <div class="row">
      <label class="check"><input type="checkbox" checked={c.tint !== ""} onchange={(e) => { c.tint = e.currentTarget.checked ? "#50ff78" : ""; save(); }} /> {t.crosshair.tint}</label>
      {#if c.tint}<input type="color" bind:value={c.tint} onchange={() => save()} />{/if}
    </div>
    <div class="row">
      <label class="field">{t.crosshair.offsetX} <input type="number" min="-50" max="50" bind:value={c.offset_x} onchange={() => save()} /></label>
      <label class="field">{t.crosshair.offsetY} <input type="number" min="-50" max="50" bind:value={c.offset_y} onchange={() => save()} /></label>
    </div>
    <label class="field">{t.crosshair.monitor}
      <select bind:value={c.monitor} onchange={() => save()}>
        <option value="">{t.crosshair.primary}</option>
        {#each monitors as m (m.name)}
          <option value={m.name}>{t.crosshair.monitorOption(m.name, m.width, m.height, m.scale_factor)}</option>
        {/each}
      </select>
    </label>
    <div class="row">
      <HotkeyInput label={t.crosshair.hkToggle} bind:value={c.hotkey_toggle} others={others(c.hotkey_toggle)} onchange={() => save()} />
      <HotkeyInput label={t.crosshair.hkNext} bind:value={c.hotkey_cycle} others={others(c.hotkey_cycle)} onchange={() => save()} />
    </div>
    <label class="check"><input type="checkbox" bind:checked={c.auto_hide} onchange={() => save()} /> {t.crosshair.autoHide}</label>
    <GameWindowPicker {config} {save} {notify} />
    <details class="section small">
      <summary>{t.crosshair.aboveFullscreen} · {t.common.learnMore}</summary>
      <p class="muted">{t.crosshair.autoHideHint}</p>
      <p class="muted">{t.crosshair.backendHint}</p>
    </details>
  </section>
  <HitFeedback {config} {items} {save} {notify} />
</div>

<style>
  .cols {
    grid-template-columns: 1fr 1fr;
    align-items: start;
  }
  .lib {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(110px, 1fr));
    gap: 0.5rem;
  }
  .xh {
    display: grid;
    justify-items: center;
    gap: 0.35rem;
    padding: 0.6rem 0.3rem;
    background: repeating-conic-gradient(#2a3140 0% 25%, #222833 0% 50%) 50% / 12px 12px;
  }
  .xh.sel {
    border-color: var(--accent);
    box-shadow: 0 0 0 1px var(--accent);
  }
  .xh img {
    image-rendering: pixelated;
  }
  .pvs {
    display: grid;
    grid-template-columns: minmax(120px, 1fr) 2fr;
    gap: var(--s1);
  }
  .pv {
    display: grid;
    place-items: center;
    align-content: center;
    gap: 0.4rem;
    margin: 0;
    min-height: 180px;
    max-height: 420px;
    overflow: auto;
    border-radius: 8px;
    background: linear-gradient(135deg, #6b7a55, #33424f 50%, #b8c2c9);
  }
  .pv figcaption {
    color: #fff;
    text-shadow: 0 1px 2px #000;
  }
  .sizerow {
    display: flex;
    gap: var(--s1);
    align-items: center;
  }
  .sizerow input[type="range"] {
    flex: 1;
  }
  .sizerow .pct {
    width: 5rem;
  }
  button.mini {
    min-width: 2rem;
    padding: 0.15rem 0.5rem;
  }
  input[type="number"] {
    width: 6rem;
  }
</style>
