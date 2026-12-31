<script lang="ts">
  import { onMount, untrack, type Snippet } from "svelte";
  import { SvelteMap } from "svelte/reactivity";
  import { t } from "../i18n";
  import { api, errorText, inTauri, on } from "../api";
  import { ago, faction, worldName } from "../format";
  import type { Snapshot } from "../types";
  import Icon from "../Icon.svelte";
  import raw from "./regions.json";
  import { demoTerritory } from "./demo";
  import {
    CONTINENTS, HALF, MAP_WORLDS, SQUARE, addChanges, attackers, bounds, changes, contested, continentOf, countdown, drawn, gridOf, held, isFront, kind, neighbours, placeLabels, progress, running, share, WARPGATE, typeName, withUpdate,
    type Capture, type Change, type FacilityUpdate, type Kind, type Label, type MapData, type ReaderState, type Region, type Territory, type TimerUpdate,
  } from "./map";

  /** The map with its bar and side panel; `actions`: buttons at the end of the bar. */
  let { snapshot, actions }: { snapshot: Snapshot | null; actions?: Snippet } = $props();

  const data = raw as unknown as MapData;
  const REFRESH_MS = 30_000;
  /** Captured and defended bases are marked on the map for five minutes. */
  const FRESH_SECS = 300;
  const STORE = "map-view";

  interface Prefs { world: number; zone: number; follow: boolean; terrain: boolean; lattice: boolean; grid: boolean; names: boolean; contested: boolean; panel: boolean }
  const prefs = $state<Prefs>({ world: 10, zone: 2, follow: true, terrain: true, lattice: true, grid: false, names: false, contested: true, panel: true });
  try {
    Object.assign(prefs, JSON.parse(localStorage.getItem(STORE) ?? "{}"));
  } catch {
    // no storage or damaged: defaults
  }
  if (!MAP_WORLDS.some((w) => w === prefs.world)) prefs.world = 10;
  prefs.zone = continentOf(prefs.zone) ?? 2;
  $effect(() => {
    const s = JSON.stringify(prefs);
    try {
      localStorage.setItem(STORE, s);
    } catch {
      // not saved: only the settings of this view are lost
    }
  });

  // ---- live control ----
  let live = $state.raw<Territory | null>(null);
  let error = $state<string | null>(null);
  let now = $state(Date.now() / 1000);
  let log = $state.raw<Change[]>([]);
  /** Read from the in-game map, see `map_reader.rs`. */
  let captures = $state.raw<Capture[]>([]);
  let reader = $state<ReaderState>("off");
  /** Runs every second, only while a timer is shown. */
  let second = $state(Date.now() / 1000);
  let demoStep = 0;
  /** The newest request wins (server changed while one was under way). */
  let request = 0;
  /** News while a request is under way: its answer can be older. */
  let news: { updates: FacilityUpdate[]; timers: TimerUpdate | null } = { updates: [], timers: null };

  async function refresh() {
    const mine = ++request;
    const world = prefs.world;
    news = { updates: [], timers: null };
    try {
      const answer = inTauri() ? await api.territory(world) : demoTerritory(data, world, demoStep++);
      if (mine !== request) return;
      const next = news.updates.reduce(withUpdate, answer);
      log = addChanges(log, [...changes(live, next, data), ...next.events], Date.now() / 1000);
      live = next;
      // the demo starts its timers only once
      if (inTauri() || !captures.length) captures = news.timers?.captures ?? next.captures;
      reader = news.timers?.reader ?? next.reader;
      error = null;
    } catch (e) {
      if (mine === request) error = errorText(e);
    }
  }

  function update(u: FacilityUpdate) {
    news.updates.push(u);
    // before the first answer: that one brings the event along
    if (!live || u.world_id !== prefs.world) return;
    now = Date.now() / 1000;
    live = withUpdate(live, u);
    log = addChanges(log, [u], now);
  }

  function timers(u: TimerUpdate) {
    reader = u.reader;
    if (u.world_id !== prefs.world && u.captures.length) return;
    news.timers = u;
    captures = u.captures;
    // without a session: the continent that is open in the game
    const zone = u.captures[0]?.zone;
    if (prefs.follow && here == null && zone && !u.captures.some((c) => c.zone === prefs.zone)) prefs.zone = zone;
  }

  $effect(() => {
    void prefs.world;
    untrack(() => {
      live = null;
      log = [];
      captures = [];
      error = null;
      refresh();
    });
  });

  onMount(() => {
    // hidden (other page, minimized): no requests
    const poll = setInterval(() => !document.hidden && refresh(), REFRESH_MS);
    const clock = setInterval(() => (now = Date.now() / 1000), 5000);
    const shown = () => !document.hidden && refresh();
    document.addEventListener("visibilitychange", shown);
    // another service ID or a new connection: try again at once
    const un = inTauri() ? [on("config-changed", () => refresh()), on("facility-control", update), on("map-timers", timers), on("facility-history", () => refresh())] : [];
    return () => {
      clearInterval(poll);
      clearInterval(clock);
      document.removeEventListener("visibilitychange", shown);
      for (const u of un) u.then((f) => f());
    };
  });

  // ---- follow the running session ----
  const here = $derived(continentOf(snapshot?.zone_id));
  $effect(() => {
    if (!prefs.follow) return;
    const world = snapshot?.world_id;
    if (world != null && MAP_WORLDS.some((w) => w === world)) prefs.world = world;
    if (here != null) prefs.zone = here;
  });
  function pick(zone: number) {
    if (zone === prefs.zone) return;
    // choosing another continent by hand ends following, else it jumps back
    if (here != null && zone !== here) prefs.follow = false;
    prefs.zone = zone;
  }
  function pickWorld(world: number) {
    if (snapshot?.world_id != null && world !== snapshot.world_id) prefs.follow = false;
    prefs.world = world;
  }

  // ---- the shown continent ----
  const cont = $derived(data[prefs.zone]!);
  const contName = $derived(CONTINENTS.find((c) => c.id === prefs.zone)!.name);
  const owners = $derived(live?.zones[prefs.zone]);
  const shares = $derived(new Map<number, ReturnType<typeof share>>(CONTINENTS.map((c) => [c.id, share(data[c.id]!, live?.zones[c.id])])));
  /** Region → held (true) or captured; the newest entry counts. */
  const fresh = $derived(new Map(log.filter((c) => c.zone === prefs.zone && c.at > now - FRESH_SECS).toReversed().map((c) => [c.region, held(c)])));
  /** Probably fought over right now (see `contested`). */
  const hot = $derived(prefs.contested ? contested(cont, prefs.zone, owners, log, now).filter((h) => !activeBy.has(h.region.id)) : []);
  const hotBy = $derived(new Map(hot.map((h) => [h.region.id, h])));
  /** Captures under way; they are certain, the estimate steps back. */
  const active = $derived(running(captures, prefs.zone));
  const activeBy = $derived(new Map(active.map((c) => [c.region, c])));
  $effect(() => {
    if (!active.length) return;
    second = Date.now() / 1000;
    const tick = setInterval(() => (second = Date.now() / 1000), 1000);
    return () => clearInterval(tick);
  });
  let selectedId = $state<number | null>(null);
  const selIndex = $derived(cont.regions.findIndex((r) => r.id === selectedId));
  const selected = $derived(selIndex < 0 ? null : cont.regions[selIndex]!);
  const linked = $derived(selIndex < 0 ? [] : neighbours(cont, selIndex));
  const path = (r: Region) => r.o.map((l) => `M${l.map(([e, n]) => `${e} ${-n}`).join("L")}Z`).join("");
  const paths = new SvelteMap<number, { r: Region; d: string }[]>();
  const shapes = $derived.by(() => {
    const zone = prefs.zone;
    return untrack(() => {
      let s = paths.get(zone);
      if (!s) paths.set(zone, (s = drawn(cont).map((r) => ({ r, d: path(r) }))));
      return s;
    });
  });
  const stale = $derived(live != null && now - live.fetched_at > 120);

  // ---- terrain (loaded once per continent, cached by the app) ----
  const terrains = new SvelteMap<number, string>();
  let noTerrain = $state(false);
  /** Browser preview only: folder with <zone>.webp. */
  const previewTerrain = inTauri() ? null : new URLSearchParams(location.search).get("terrain");
  async function loadTerrain(zone: number) {
    noTerrain = false;
    if (terrains.has(zone)) return;
    try {
      if (inTauri()) terrains.set(zone, await api.mapTerrain(zone));
      else if (previewTerrain) terrains.set(zone, `${previewTerrain}/${zone}.webp`);
    } catch {
      if (zone === prefs.zone) noTerrain = true;
    }
  }
  $effect(() => {
    const zone = prefs.zone;
    if (prefs.terrain) untrack(() => loadTerrain(zone));
    else noTerrain = false;
  });
  const terrain = $derived(prefs.terrain ? terrains.get(prefs.zone) : undefined);

  function show(c: Change) {
    pick(c.zone);
    selectedId = c.region;
  }

  // ---- pan and zoom ----
  let w = $state(0);
  let h = $state(0);
  /** The continents fill only part of their square: fit the land, not the sea. */
  const box = $derived(bounds(cont));
  const fit = $derived(Math.max((box.w + 500) / Math.max(1, w), (box.h + 700) / Math.max(1, h)));
  let zoom = $state(1);
  let cx = $state(0);
  let cy = $state(0);
  /** Metres per pixel. */
  const k = $derived(fit / zoom);
  $effect(() => {
    void prefs.zone;
    zoom = 1;
    cx = box.x;
    cy = box.y;
  });
  function clampView() {
    const lx = Math.max(0, (fit * w - w * k) / 2);
    const ly = Math.max(0, (fit * h - h * k) / 2);
    cx = Math.max(box.x - lx, Math.min(box.x + lx, cx));
    cy = Math.max(box.y - ly, Math.min(box.y + ly, cy));
  }
  let svg = $state<SVGSVGElement>();
  function zoomBy(f: number, at?: { x: number; y: number }) {
    const next = Math.max(1, Math.min(12, zoom * f));
    if (at && svg) {
      const b = svg.getBoundingClientRect();
      const dx = at.x - b.left - w / 2;
      const dy = at.y - b.top - h / 2;
      cx += dx * (k - fit / next);
      cy += dy * (k - fit / next);
    }
    zoom = next;
    clampView();
  }
  let drag: { id: number; x: number; y: number; moved: boolean } | null = null;
  function down(e: PointerEvent) {
    if (e.button === 0) drag = { id: e.pointerId, x: e.clientX, y: e.clientY, moved: false };
  }
  function move(e: PointerEvent) {
    if (!drag || drag.id !== e.pointerId) return;
    const dx = e.clientX - drag.x;
    const dy = e.clientY - drag.y;
    if (!drag.moved && Math.hypot(dx, dy) < 4) return;
    if (!drag.moved) svg?.setPointerCapture(e.pointerId);
    drag = { ...drag, x: e.clientX, y: e.clientY, moved: true };
    cx -= dx * k;
    cy -= dy * k;
    clampView();
  }
  let dragged = false;
  function up() {
    dragged = drag?.moved ?? false;
    drag = null;
  }
  function choose(id: number) {
    // the click after a drag selects nothing
    if (!dragged) selectedId = selectedId === id ? null : id;
    dragged = false;
  }
  function key(e: KeyboardEvent) {
    const step = 60 * k;
    if (e.key === "+" || e.key === "=") zoomBy(1.4);
    else if (e.key === "-") zoomBy(1 / 1.4);
    else if (e.key === "0") zoomBy(0.01);
    else if (e.key === "ArrowLeft") cx -= step;
    else if (e.key === "ArrowRight") cx += step;
    else if (e.key === "ArrowUp") cy -= step;
    else if (e.key === "ArrowDown") cy += step;
    else return;
    e.preventDefault();
    clampView();
  }
  /** Wheel listener that may call preventDefault (Svelte's are passive). */
  function wheel(node: SVGSVGElement) {
    const f = (e: WheelEvent) => {
      e.preventDefault();
      zoomBy(e.deltaY > 0 ? 1 / 1.2 : 1.2, { x: e.clientX, y: e.clientY });
    };
    node.addEventListener("wheel", f, { passive: false });
    return () => node.removeEventListener("wheel", f);
  }

  const named = (r: Region) => {
    if (!r.p) return false;
    const kd = kind(r.t);
    return prefs.names || r.id === selectedId || fresh.has(r.id) || hotBy.has(r.id) || activeBy.has(r.id) || kd === "major" || kd === "gate" || (kd === "large" ? k < 7.5 : k < 4.5);
  };
  /** Metres per unit of the symbols: they shrink a little in a small window. */
  const u = $derived(k * Math.max(0.65, Math.min(1.25, 9.5 / k)));
  const RADIUS: Record<Kind, number> = { gate: 10, major: 9.5, large: 7, small: 5.5 };
  const FONT: Record<Kind, number> = { gate: 12, major: 12, large: 10.5, small: 10 };
  /** Drawings inside the symbols, 10 × 10 units around the middle. */
  const GLYPH: Record<number, string> = {
    2: "M1-5L-3.4 1H-.4L-1 5L3.4-1H.4Z",
    3: "M-1.6-4.6H1.6M-1-4.4V-1L-3.6 4H3.6L1-1V-4.4",
    4: "M-3.6-3.6h2.6v2.6h-2.6zM1-3.6h2.6v2.6h-2.6zM-3.6 1h2.6v2.6h-2.6zM1 1h2.6v2.6h-2.6z",
    5: "M-3.2 3V-1.4L-1.6-3H1.6L3.2-1.4V3H1V.6H-1V3Z",
    7: "M0-4.8L4.2 3.4L0 1.4L-4.2 3.4Z",
    16: "M1-5L-3.4 1H-.4L-1 5L3.4-1H.4Z",
  };
  const glyph = (t: number) => GLYPH[t] ?? (kind(t) === "major" ? "M0-4L4 0L0 4L-4 0Z" : kind(t) === "large" ? GLYPH[5]! : "M-1.6 0a1.6 1.6 0 1 0 3.2 0a1.6 1.6 0 1 0-3.2 0");
  /** Part of a ring that is open at the bottom, as on the in-game map. */
  function arc(p: [number, number], r: number, from: number, to: number): string {
    const at = (s: number) => {
      const a = ((s - 0.5) * 250 * Math.PI) / 180;
      return `${p[0] + r * Math.sin(a)} ${-p[1] - r * Math.cos(a)}`;
    };
    return `M${at(from)}A${r} ${r} 0 ${(to - from) * 250 > 180 ? 1 : 0} 1 ${at(to)}`;
  }
  /** Pixels from the middle of a base to the text below it. */
  const below = (r: Region) => (RADIUS[kind(r.t)] * u) / k + 4;
  const labels = $derived.by(() => {
    const all: Label[] = [];
    const taken: Pick<Label, "x" | "y" | "w" | "h">[] = [];
    for (const r of cont.regions) {
      if (!r.p) continue;
      const kd = kind(r.t);
      const [x, y] = [r.p[0] / k, -r.p[1] / k];
      const size = (RADIUS[kd] * u) / k;
      taken.push({ x, y: y - size, w: 2 * size, h: 2 * size });
      const timer = activeBy.has(r.id);
      if (timer) taken.push({ x, y: y + below(r), w: 38, h: 17 });
      if (!named(r)) continue;
      const rank = r.id === selectedId ? 0 : timer ? 1 : kd === "gate" ? 2 : kd === "major" ? 3 : hotBy.has(r.id) || fresh.has(r.id) ? 4 : kd === "large" ? 5 : 6;
      all.push({ id: r.id, x, y: y + below(r) + (timer ? 18 : 0), w: r.n.length * FONT[kd] * 0.56, h: FONT[kd] + 2, rank, above: y - size - FONT[kd] - (timer ? 10 : 4) });
    }
    return placeLabels(all, taken);
  });
  const pct = (n: number, total: number) => (total ? Math.round((n * 100) / total) : 0);
  const regionName = (zone: number, id: number) => data[zone]?.regions.find((r) => r.id === id)?.n ?? "?";
  const lines = Array.from({ length: 15 }, (_, i) => -HALF + (i + 1) * SQUARE);
</script>

<div class="map">
  <div class="bar">
    <div class="conts" role="tablist" aria-label={t.map.continents}>
      {#each CONTINENTS as c (c.id)}
        {const s = $derived(shares.get(c.id)!)}
        <button role="tab" aria-selected={prefs.zone === c.id} class={["cont", { on: prefs.zone === c.id }]} onclick={() => pick(c.id)}>
          <span class="cn">
            {#if here === c.id}<span class="you" title={t.map.youAreHere}></span>{/if}{c.name}{#if s.locked}<span class="lock" style:color="var(--f{s.locked})" title={t.map.lockedBy(faction(s.locked).name)}><Icon name="lock" size={12} /></span>{/if}
          </span>
          <span class="share" aria-hidden="true">
            {#each s.held as n, i (i)}{#if n}<i style:flex={n} style:background="var(--f{i + 1})"></i>{/if}{/each}
          </span>
        </button>
      {/each}
    </div>
    <div class="tools">
      <select aria-label={t.map.server} value={prefs.world} onchange={(e) => pickWorld(Number(e.currentTarget.value))}>
        {#each MAP_WORLDS as id (id)}<option value={id}>{worldName(id)}</option>{/each}
      </select>
      <button class={["tg", { on: prefs.follow }]} aria-pressed={prefs.follow} title={t.map.followHint} onclick={() => (prefs.follow = !prefs.follow)}><Icon name="crosshair" size={15} />{t.map.follow}</button>
      {@render actions?.()}
    </div>
  </div>

  <div class={["body", { wide: prefs.panel }]}>
    <div class={["view", { sea: terrain }]} bind:clientWidth={w} bind:clientHeight={h}>
      <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
      <svg
        bind:this={svg}
        role="application"
        aria-label={t.map.label(contName)}
        tabindex="0"
        viewBox="{cx - (w * k) / 2} {cy - (h * k) / 2} {w * k} {h * k}"
        onpointerdown={down}
        onpointermove={move}
        onpointerup={up}
        onpointercancel={up}
        onkeydown={key}
        class={{ terrain }}
        {@attach wheel}
      >
        {#if terrain}<image class="ground" href={terrain} x={-HALF} y={-HALF} width={2 * HALF} height={2 * HALF} preserveAspectRatio="none" />{/if}
        {#each shapes as { r, d } (r.id)}
          {const f = $derived(owners?.[r.id] ?? 0)}
          <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
          <path {d} class={["region", { sel: r.id === selectedId }]} style:--fc={f ? `var(--f${f})` : "var(--muted)"} onclick={() => choose(r.id)} />
        {/each}
        <defs>
          {#each [1, 2, 3, 4] as f (f)}
            <pattern id="hot-{f}" width="9" height="9" patternUnits="userSpaceOnUse" patternTransform="scale({k}) rotate(45)">
              <rect width="4" height="9" style:fill="var(--f{f})" />
            </pattern>
          {/each}
        </defs>
        {#each shapes as { r, d } (r.id)}
          {const h = $derived(hotBy.get(r.id))}
          {#if h}<path {d} class="hot" fill="url(#hot-{h.attackers[0]})" />{/if}
        {/each}
        {#each shapes as { r, d } (r.id)}
          {const c = $derived(activeBy.get(r.id))}
          {#if c}<path {d} class="active" style:--lc={c.leader ? `var(--f${c.leader})` : "var(--warn)"} />{/if}
        {/each}
        {#each shapes as { r, d } (r.id)}
          {#if fresh.has(r.id)}<path {d} class={["fresh", { held: fresh.get(r.id) }]} />{/if}
        {/each}
        {#if selected}<path d={path(selected)} class="outline" />{/if}
        {#if prefs.grid}
          {#each lines as v (v)}
            <line class="gl" x1={v} y1={-HALF} x2={v} y2={HALF} /><line class="gl" x1={-HALF} y1={v} x2={HALF} y2={v} />
          {/each}
          {#each [-HALF, ...lines] as v, i (v)}
            <text class="gt" x={v + SQUARE / 2} y={Math.max(-HALF, cy - (h * k) / 2) + 14 * k} font-size={11 * k}>{"ABCDEFGHIJKLMNOP"[i]}</text>
            <text class="gt" x={Math.max(-HALF, cx - (w * k) / 2) + 12 * k} y={v + SQUARE / 2 + 4 * k} font-size={11 * k}>{i + 1}</text>
          {/each}
        {/if}
        {#if prefs.lattice}
          {#each cont.links as [a, b] (`${a}-${b}`)}
            {const ra = $derived(cont.regions[a]!)}
            {const rb = $derived(cont.regions[b]!)}
            {const fa = $derived(owners?.[ra.id])}
            <line
              class={["link", { front: isFront(fa, owners?.[rb.id]) }]}
              style:--fc={fa ? `var(--f${fa})` : "var(--muted)"}
              x1={ra.p![0]} y1={-ra.p![1]} x2={rb.p![0]} y2={-rb.p![1]}
            />
          {/each}
        {/if}
        <g class="bases">
          {#each cont.regions as r (r.id)}
            {#if r.p}
              {const f = $derived(owners?.[r.id] ?? 0)}
              {const c = $derived(activeBy.get(r.id))}
              {const size = $derived(RADIUS[kind(r.t)] * u)}
              {#if c}
                {const part = $derived(c.ends == null ? 0 : progress(c.ends, second))}
                <path class="ring back" d={arc(r.p, size + 4.5 * u, 0, 1)} />
                <path class={["ring rest", { unread: c.ends == null }]} d={arc(r.p, size + 4.5 * u, 0, 1)} />
                {#if part}<path class="ring" style:--lc={c.leader ? `var(--f${c.leader})` : "var(--warn)"} d={arc(r.p, size + 4.5 * u, 1 - part, 1)} />{/if}
              {/if}
              <circle class="base" style:--fc={f ? `var(--f${f})` : "var(--muted)"} cx={r.p[0]} cy={-r.p[1]} r={size} />
              <path class={["glyph", { line: r.t === 3 }]} d={glyph(r.t)} transform="translate({r.p[0]} {-r.p[1]}) scale({kind(r.t) === "major" || kind(r.t) === "gate" ? 1.15 * u : u})" />
            {/if}
          {/each}
          {#each cont.regions as r (r.id)}
            {const c = $derived(activeBy.get(r.id))}
            {#if c && r.p}
              {const y = $derived(-r.p[1] + below(r) * k)}
              <rect class="pill" style:--lc={c.leader ? `var(--f${c.leader})` : "var(--warn)"} x={r.p[0] - 19 * k} {y} width={38 * k} height={17 * k} rx={5 * k} />
              <text class="timer" x={r.p[0]} y={y + 13 * k} font-size={13 * k}>{c.ends == null ? "?" : countdown(c.ends, second)}</text>
            {/if}
          {/each}
          {#each cont.regions as r (r.id)}
            {const top = $derived(labels.get(r.id))}
            {#if r.p && top != null}
              {const kd = $derived(kind(r.t))}
              <text class="name n-{kd}" x={r.p[0]} y={(top + FONT[kd]) * k} font-size={FONT[kd] * k}>{r.n}</text>
            {/if}
          {/each}
        </g>
      </svg>

      <div class="zoom">
        <button aria-label={t.map.zoomIn} title={t.map.zoomIn} onclick={() => zoomBy(1.5)}>+</button>
        <button aria-label={t.map.zoomOut} title={t.map.zoomOut} onclick={() => zoomBy(1 / 1.5)}>−</button>
        <button aria-label={t.map.zoomReset} title={t.map.zoomReset} disabled={zoom === 1} onclick={() => zoomBy(0.01)}><Icon name="reset" size={14} /></button>
      </div>
      <div class="layers">
        <button class={["tg", { on: prefs.terrain }]} aria-pressed={prefs.terrain} onclick={() => (prefs.terrain = !prefs.terrain)}>{t.map.terrain}</button>
        <button class={["tg", { on: prefs.lattice }]} aria-pressed={prefs.lattice} onclick={() => (prefs.lattice = !prefs.lattice)}>{t.map.lattice}</button>
        <button class={["tg", { on: prefs.contested }]} aria-pressed={prefs.contested} title={t.map.contestedHint} onclick={() => (prefs.contested = !prefs.contested)}>{t.map.contested}</button>
        <button class={["tg", { on: prefs.names }]} aria-pressed={prefs.names} onclick={() => (prefs.names = !prefs.names)}>{t.map.names}</button>
        <button class={["tg", { on: prefs.grid }]} aria-pressed={prefs.grid} onclick={() => (prefs.grid = !prefs.grid)}>{t.map.grid}</button>
        <button class={["tg", { on: prefs.panel }]} aria-pressed={prefs.panel} onclick={() => (prefs.panel = !prefs.panel)}>{t.map.panel}</button>
      </div>
      {#if error}
        <div class="note" role="alert"><Icon name="alert" size={15} />{live ? t.map.outdated(ago(live.fetched_at, now)) : t.map.unavailable} <button onclick={refresh}>{t.map.retry}</button></div>
      {:else if !live}
        <div class="note" role="status">{t.map.loading}</div>
      {:else if noTerrain}
        <div class="note" role="status">{t.map.terrainFailed} <button onclick={() => loadTerrain(prefs.zone)}>{t.map.retry}</button></div>
      {/if}
    </div>

    {#if prefs.panel}
      {const s = $derived(shares.get(prefs.zone)!)}
      <aside>
        <section>
          <h2>{contName}</h2>
          {#if s.locked}<p class="small muted">{t.map.lockedBy(faction(s.locked).name)}</p>{/if}
          {#each s.held as n, i (i)}
            <div class="row">
              <span class="fac" style:--fc="var(--f{i + 1})">{faction(i + 1).short}</span>
              <span class="meter"><i style:width="{pct(n, s.total)}%" style:background="var(--f{i + 1})"></i></span>
              <span class="num">{pct(n, s.total)} %</span>
              <span class="num muted small">{n}</span>
            </div>
          {/each}
        </section>

        {#if selected}
          {const f = $derived(owners?.[selected.id])}
          <section aria-live="polite">
            <div class="sh"><h2>{selected.n || t.map.territory}</h2><button class="close" aria-label={t.map.close} onclick={() => (selectedId = null)}><Icon name="x" size={14} /></button></div>
            <p class="small muted">{typeName(selected.t)}{selected.p ? ` · ${gridOf(selected.p)}` : ""}</p>
            {#if f}<p><span class="fac" style:--fc="var(--f{f})">{faction(f).short}</span> {t.map.heldBy(faction(f).name)}</p>{/if}
            {#if owners && selected.t && selected.t !== WARPGATE}
              {const by = $derived(attackers(cont, selIndex, owners))}
              <p class="small muted">{by.length ? t.map.openTo(by.map((x) => faction(x).short).join(", ")) : t.map.notOpen}{#if activeBy.get(selected.id)?.ends != null}{" "}<span class="hotnow">{t.map.timerNow(countdown(activeBy.get(selected.id)!.ends!, second))}</span>{:else if hotBy.has(selected.id)}{" "}<span class="hotnow">{t.map.contestedNow}</span>{/if}</p>
            {/if}
            {#if linked.length}
              <h3>{t.map.linked}</h3>
              <ul>
                {#each linked as r (r.id)}
                  {const lf = $derived(owners?.[r.id])}
                  <li><button class="item" onclick={() => (selectedId = r.id)}>
                    <span class="fac" style:--fc={lf ? `var(--f${lf})` : "var(--muted)"}>{lf ? faction(lf).short : "?"}</span><span class="cut">{r.n}</span>{#if isFront(f, lf)}<span class="badge">{t.map.front}</span>{/if}
                  </button></li>
                {/each}
              </ul>
            {/if}
          </section>
        {/if}

        {#if active.length}
          <section>
            <h2 title={t.map.timersHint}>{t.map.timers}</h2>
            <ul>
              {#each active as c (c.region)}
                {const f = $derived(owners?.[c.region])}
                <li><button class="item" onclick={() => (selectedId = c.region)}>
                  <span class="fac" style:--fc={c.leader ? `var(--f${c.leader})` : "var(--warn)"}>{c.leader ? faction(c.leader).short : "?"}</span>
                  <span class="cap"><span>{regionName(c.zone, c.region)}</span><span class="small muted">{f ? `${t.map.heldBy(faction(f).short)} · ` : ""}{c.ends == null ? `${t.map.timerUnread} · ` : ""}{t.map.seen(ago(c.seen, second))}</span></span>
                  {#if c.ends != null}<span class="left">{countdown(c.ends, second)}</span>{/if}
                </button></li>
              {/each}
            </ul>
          </section>
        {/if}

        {#if prefs.contested && hot.length}
          <section>
            <h2 title={t.map.contestedHint}>{t.map.contestedTitle}</h2>
            <ul>
              {#each hot.slice(0, 8) as h (h.region.id)}
                <li><button class="item" onclick={() => (selectedId = h.region.id)}>
                  <span class="fac" style:--fc="var(--f{h.attackers[0]})">{faction(h.attackers[0]!).short}</span>
                  <span class="cap"><span>{h.region.n}</span><span class="small muted">{t.map.heldBy(faction(h.owner).short)} · {h.via ? t.map.via(h.via.n) : t.map.defended} · {ago(h.at, now)}</span></span>
                </button></li>
              {/each}
            </ul>
            <p class="small muted">{t.map.contestedNote}</p>
          </section>
        {/if}

        <section class="log">
          <h2>{t.map.captures}</h2>
          {#if log.length}
            <ul>
              {#each log.slice(0, 40) as c (`${c.region}-${c.at}-${c.to}-${held(c)}`)}
                <li><button class="item" onclick={() => show(c)}>
                  <span class="fac" style:--fc="var(--f{c.to})">{faction(c.to).short}</span>
                  <span class="cap"><span>{regionName(c.zone, c.region)}{#if c.outfit}{" "}<span class="muted">[{c.outfit}]</span>{/if}</span><span class="small muted">{CONTINENTS.find((x) => x.id === c.zone)?.name} · {held(c) ? t.map.defended : c.from ? t.map.from(faction(c.from).short) : t.map.captured} · {ago(c.at, now)}</span></span>
                </button></li>
              {/each}
            </ul>
          {:else}
            <p class="small muted">{t.map.noCaptures}</p>
          {/if}
        </section>
        {#if reader !== "off"}<p class="small muted foot">{t.map.reader[reader]}</p>{/if}
        {#if live}<p class={["small", stale ? "warn" : "muted", { foot: reader === "off" }]}>{live.live ? t.map.live : t.map.updated(ago(live.fetched_at, now))}</p>{/if}
      </aside>
    {/if}
  </div>
</div>

<style>
  .map {
    --f1: #a06bf0;
    --f2: #3d8fe8;
    --f3: #e0484d;
    --f4: #9aa3ae;
    display: flex;
    flex-direction: column;
    height: 100%;
    min-height: 0;
    gap: var(--s1);
  }
  .bar,
  .tools,
  .layers {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    align-items: center;
  }
  .bar {
    justify-content: space-between;
    gap: var(--s1) var(--s2);
  }
  .conts {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .cont {
    display: grid;
    gap: 5px;
    min-width: 92px;
    padding: 7px 10px;
    text-align: left;
  }
  .cont.on {
    border-color: var(--accent);
    background: color-mix(in srgb, var(--accent) 14%, var(--panel));
  }
  .cn {
    display: flex;
    gap: 5px;
    align-items: center;
    font-weight: 600;
  }
  .lock {
    display: inline-flex;
    margin-left: auto;
  }
  .you {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--accent);
    box-shadow: 0 0 0 3px color-mix(in srgb, var(--accent) 30%, transparent);
  }
  .share {
    display: flex;
    gap: 1px;
    height: 4px;
    border-radius: 2px;
    overflow: hidden;
    background: var(--line);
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
  .body {
    flex: 1;
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: var(--s1);
    min-height: 0;
  }
  .body.wide {
    grid-template-columns: minmax(0, 1fr) 264px;
  }
  .view {
    position: relative;
    min-height: 0;
    overflow: hidden;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--bg-2);
  }
  svg[role="application"] {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    touch-action: none;
    user-select: none;
    cursor: grab;
  }
  svg[role="application"]:active {
    cursor: grabbing;
  }
  svg[role="application"]:focus {
    outline: none;
  }
  svg[role="application"]:focus-visible {
    outline: 2px solid var(--accent);
    outline-offset: -3px;
  }
  .region {
    fill: color-mix(in srgb, var(--fc) 34%, var(--bg));
    stroke: var(--bg);
    stroke-width: 1.5px;
    vector-effect: non-scaling-stroke;
    cursor: pointer;
    transition: fill 0.4s;
  }
  .region:hover {
    fill: color-mix(in srgb, var(--fc) 50%, var(--bg));
  }
  /* the colour of the sea in the pictures */
  .view.sea {
    background: #060f11;
  }
  .ground {
    pointer-events: none;
  }
  /* over the terrain: a tint in the colour of the owner, dark lines as in the game */
  .terrain .region {
    fill: color-mix(in srgb, var(--fc) 42%, transparent);
    stroke: rgb(0 0 0 / 0.6);
    stroke-width: 1px;
  }
  .terrain .region:hover {
    fill: color-mix(in srgb, var(--fc) 56%, transparent);
  }
  .terrain .link {
    stroke: color-mix(in srgb, var(--fc) 25%, #fff);
    opacity: 0.85;
  }
  /* the pictures are the same in both colour schemes */
  .terrain .name,
  .terrain .gt {
    fill: #fff;
    stroke: #0b0e13;
    stroke-width: 3px;
    paint-order: stroke;
    vector-effect: non-scaling-stroke;
  }
  .terrain .gl {
    stroke: #fff;
    opacity: 0.25;
  }
  .terrain .outline {
    stroke: #fff;
  }
  .terrain .fresh,
  .terrain .link.front {
    stroke: #ffc93c;
  }
  .outline,
  .fresh {
    fill: none;
    vector-effect: non-scaling-stroke;
    pointer-events: none;
  }
  .outline {
    stroke: var(--text);
    stroke-width: 2.5px;
  }
  .fresh {
    stroke: var(--warn);
    stroke-width: 2.5px;
    animation: pulse 2s ease-in-out infinite;
  }
  /* probably contested: stripes in the colour of the attacker */
  .hot {
    opacity: 0.5;
    pointer-events: none;
  }
  /* a capture under way: filled and framed in the colour it runs for */
  .active {
    fill: color-mix(in srgb, var(--lc) 30%, transparent);
    stroke: color-mix(in srgb, var(--lc) 70%, #fff);
    stroke-width: 2.5px;
    vector-effect: non-scaling-stroke;
    pointer-events: none;
  }
  .ring {
    fill: none;
    stroke: var(--lc);
    stroke-width: 3px;
    vector-effect: non-scaling-stroke;
  }
  .ring.back {
    stroke: #0b0e13;
    stroke-width: 6px;
  }
  .ring.rest {
    stroke: #fff;
  }
  .ring.unread {
    stroke: var(--warn);
    stroke-dasharray: 4 3;
  }
  .pill {
    fill: color-mix(in srgb, var(--lc) 35%, #0b0e13);
    stroke: color-mix(in srgb, var(--lc) 70%, #fff);
    stroke-width: 1px;
    vector-effect: non-scaling-stroke;
  }
  .timer {
    fill: #fff;
    text-anchor: middle;
    font-weight: 700;
    font-variant-numeric: tabular-nums;
  }
  .left {
    margin-left: auto;
    font-weight: 700;
    font-variant-numeric: tabular-nums;
  }
  .hotnow {
    color: var(--warn);
  }
  /* defended: a calm line, no change of the owner */
  .fresh.held {
    stroke: var(--text);
    stroke-dasharray: 2 5;
    animation: none;
  }
  .terrain .fresh.held {
    stroke: #fff;
  }
  @keyframes pulse {
    50% {
      opacity: 0.35;
    }
  }
  .link {
    stroke: var(--fc);
    stroke-width: 1.5px;
    opacity: 0.75;
    vector-effect: non-scaling-stroke;
    pointer-events: none;
  }
  .link.front {
    stroke: var(--warn);
    stroke-width: 2.5px;
    stroke-dasharray: 6 4;
    opacity: 1;
  }
  .gl {
    stroke: var(--text);
    stroke-width: 1px;
    opacity: 0.14;
    vector-effect: non-scaling-stroke;
    pointer-events: none;
  }
  .gt {
    fill: var(--muted);
    text-anchor: middle;
    pointer-events: none;
  }
  .bases {
    pointer-events: none;
  }
  /* white symbols on the darkened colour of the owner: readable on every ground */
  .base {
    fill: color-mix(in srgb, var(--fc) 78%, #000);
    stroke: #fff;
    stroke-width: 1.5px;
    vector-effect: non-scaling-stroke;
  }
  .glyph {
    fill: #fff;
  }
  .glyph.line {
    fill: none;
    stroke: #fff;
    stroke-width: 1.2;
    stroke-linejoin: round;
  }
  .name {
    fill: var(--text);
    stroke: var(--bg);
    stroke-width: 3px;
    paint-order: stroke;
    vector-effect: non-scaling-stroke;
    text-anchor: middle;
    font-weight: 600;
  }
  .n-small,
  .n-large {
    font-weight: 500;
  }
  .zoom,
  .layers,
  .note {
    position: absolute;
  }
  .zoom {
    top: 10px;
    right: 10px;
    display: grid;
    gap: 4px;
  }
  .zoom button {
    display: grid;
    place-items: center;
    width: 32px;
    height: 32px;
    padding: 0;
    font-size: 1.1rem;
  }
  .layers {
    left: 10px;
    bottom: 10px;
  }
  .layers .tg {
    padding: 4px 10px;
    font-size: 0.82rem;
  }
  .note {
    top: 10px;
    left: 10px;
    display: flex;
    gap: 8px;
    align-items: center;
    max-width: calc(100% - 70px);
    padding: 8px 12px;
    border: 1px solid var(--line);
    border-radius: 8px;
    background: var(--panel);
  }
  aside {
    display: flex;
    flex-direction: column;
    gap: var(--s2);
    min-height: 0;
    padding: var(--s2);
    overflow-y: auto;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--panel);
  }
  aside h2 {
    margin: 0 0 6px;
    font-size: 1rem;
  }
  aside h3 {
    margin: 10px 0 4px;
    font-size: 0.82rem;
    color: var(--muted);
  }
  aside p {
    margin: 0 0 6px;
  }
  .row {
    display: grid;
    grid-template-columns: 36px 1fr 42px 24px;
    gap: 8px;
    align-items: center;
    padding: 3px 0;
  }
  .meter {
    height: 6px;
    border-radius: 3px;
    background: var(--line);
    overflow: hidden;
  }
  .meter i {
    display: block;
    height: 100%;
  }
  .row .num {
    text-align: right;
  }
  .fac {
    flex: none;
    display: inline-block;
    min-width: 34px;
    padding: 1px 6px;
    border-radius: 5px;
    border: 1px solid var(--fc);
    background: color-mix(in srgb, var(--fc) 22%, transparent);
    font-size: 0.74rem;
    font-weight: 700;
    text-align: center;
  }
  .sh {
    display: flex;
    justify-content: space-between;
    align-items: start;
  }
  .close {
    padding: 3px 5px;
    border: none;
    background: none;
    color: var(--muted);
  }
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .item {
    display: flex;
    gap: 8px;
    align-items: center;
    width: 100%;
    padding: 5px 6px;
    border: none;
    background: none;
    text-align: left;
  }
  .item:hover {
    background: var(--panel-2);
  }
  .cut {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .item .badge {
    flex: none;
    margin-left: auto;
    color: var(--warn);
  }
  .cap {
    display: grid;
    min-width: 0;
    white-space: normal;
    overflow-wrap: anywhere;
  }
  .foot {
    margin-top: auto;
  }
  .foot.warn {
    color: var(--warn);
  }
  @media (max-width: 760px) {
    .body.wide {
      grid-template-columns: minmax(0, 1fr);
      grid-template-rows: minmax(220px, 1fr) minmax(120px, 38%);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .fresh {
      animation: none;
    }
    .region {
      transition: none;
    }
  }
</style>
