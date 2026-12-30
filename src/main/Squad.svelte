<script lang="ts">
  // Squad/outfit mode: live values of friends or outfit members next to your own.
  // Sounds and crosshair feedback stay with your own active character.
  import { onMount } from "svelte";
  import { t } from "../lib/i18n";
  import Icon from "../lib/Icon.svelte";
  import { api, errorText, inTauri, on } from "../lib/api";
  import type { Config, OutfitMember, SquadEntry, SquadRow } from "../lib/types";
  import ClassIcon from "../lib/ClassIcon.svelte";
  import { ago, faction, locationLabel, num, pct } from "../lib/format";
  import { filterEntries, type EntryFilter, type EntrySort } from "../lib/squadManage";

  let { config, save, notify, go }: { config: Config; save: (c?: Config) => Promise<void>; notify: (t: string, e?: boolean) => void; go?: (p: "overlay") => void } = $props();

  const MAX = 20;
  let rows = $state<SquadRow[]>([]);
  let sortKey = $state<keyof SquadRow>("kd");
  let desc = $state(true);
  let name = $state("");
  let tag = $state("");
  let onlineOnly = $state(true);
  let busy = $state(false);
  let outfit = $state<{ outfit: string; members: OutfitMember[] } | null>(null);
  let picked = $state<string[]>([]);

  const DEMO: SquadRow[] = [
    { character_id: "1", name: "DemoSoldierTR", faction_id: 3, own: true, online: true, kills: 42, deaths: 21, revives: 3, kd: 2, kpm: 0.93, hsr: 0.26, started_at: 0, world_id: 10, zone_id: 2, world_name: "Miller", zone_name: "Indar", class: "heavy_assault" },
    { character_id: "2", name: "DemoMedicTR", faction_id: 3, own: false, online: true, kills: 18, deaths: 15, revives: 31, kd: 1.2, kpm: 0.4, hsr: 0.18, started_at: 0, world_id: 10, zone_id: 2, world_name: "Miller", zone_name: "Indar", class: "medic" },
    { character_id: "3", name: "DemoEngineerTR", faction_id: 3, own: false, online: true, kills: 25, deaths: 10, revives: 0, kd: 2.5, kpm: 0.55, hsr: 0.31, started_at: 0, world_id: 10, zone_id: 6, world_name: "Miller", zone_name: "Amerish", class: "engineer" },
    { character_id: "4", name: "DemoMaxTR", faction_id: 3, own: false, online: false, kills: 0, deaths: 0, revives: 0, kd: 0, kpm: 0, hsr: 0, started_at: null },
  ];

  const now = () => Math.floor(Date.now() / 1000);
  const DEMO_ENTRIES: SquadEntry[] = [
    { character_id: "2", name: "DemoMedicTR", faction_id: 3, status: "active", sessions: 12, last_seen: now() - 3600, added_at: now() - 86400 * 40 },
    { character_id: "3", name: "DemoEngineerTR", faction_id: 3, status: "active", sessions: 4, last_seen: now() - 86400 * 2, added_at: now() - 86400 * 10 },
    { character_id: "4", name: "DemoMaxTR", faction_id: 3, status: "paused", sessions: 0, last_seen: now() - 86400 * 20, added_at: now() - 86400 * 20 },
    { character_id: "5", name: "OldFriendNC", faction_id: 2, status: "former", sessions: 7, last_seen: now() - 86400 * 90, added_at: null },
    { character_id: "6", name: "AnotherOneVS", faction_id: 1, status: "former", sessions: 2, last_seen: now() - 86400 * 200, added_at: null },
  ];
  let entries = $state<SquadEntry[]>([]);

  async function load() {
    if (!inTauri()) {
      rows = DEMO;
      entries = DEMO_ENTRIES;
      return;
    }
    try {
      rows = await api.squadRows();
      entries = await api.squadOverview();
    } catch (e) {
      notify(errorText(e), true);
    }
  }
  onMount(() => {
    load();
    const timer = setInterval(load, 5000);
    const un = [on("snapshot", load), on("config-changed", load), on("sessions-changed", load)];
    return () => {
      clearInterval(timer);
      un.forEach((p) => p.then((f) => f()));
      // leaving the page: a removal waiting for undo is carried out now
      commitPending();
    };
  });

  // ---- managing the list: search, filter, sort, selection, undo
  let query = $state("");
  let filter = $state<EntryFilter>("all");
  let order = $state<EntrySort>("name");
  let selected = $state<string[]>([]);
  /** A removal or deletion waiting for its undo time (nothing is changed before). */
  let pending = $state<{ ids: string[]; deleteData: boolean; timer: ReturnType<typeof setTimeout> } | null>(null);
  const UNDO_MS = 8000;
  const hidden = $derived(new Set(pending?.ids ?? []));
  const shownEntries = $derived(filterEntries(entries, { query, filter, sort: order }).filter((e) => !hidden.has(e.character_id)));
  const formerIds = $derived(entries.filter((e) => e.status === "former" && !hidden.has(e.character_id)).map((e) => e.character_id));
  const allShownSelected = $derived(shownEntries.length > 0 && shownEntries.every((e) => selected.includes(e.character_id)));

  function toggleSel(id: string, on: boolean) {
    selected = on ? [...new Set([...selected, id])] : selected.filter((x) => x !== id);
  }
  function toggleAll(on: boolean) {
    const ids = shownEntries.map((e) => e.character_id);
    selected = on ? [...new Set([...selected, ...ids])] : selected.filter((x) => !ids.includes(x));
  }

  async function commitPending() {
    const p = pending;
    if (!p) return;
    clearTimeout(p.timer);
    pending = null;
    if (!inTauri()) {
      // browser preview: same outcome as the backend
      entries = entries.flatMap((e) =>
        !p.ids.includes(e.character_id) ? [e] : p.deleteData || e.sessions === 0 ? [] : [{ ...e, status: "former" as const }],
      );
      return;
    }
    try {
      const r = await api.squadRemoveMany(p.ids, p.deleteData);
      notify(t.squad.manage.done(r.removed, r.deleted_sessions));
    } catch (err) {
      notify(errorText(err), true);
    }
    await load();
  }

  /** Removes from the list (former players: deletes their sessions) after
   *  the undo time; a second removal first carries out the waiting one. */
  async function schedule(ids: string[], deleteData: boolean) {
    if (ids.length === 0) return;
    await commitPending();
    selected = selected.filter((x) => !ids.includes(x));
    const timer = setTimeout(commitPending, UNDO_MS);
    pending = { ids, deleteData, timer };
  }
  function undo() {
    if (!pending) return;
    clearTimeout(pending.timer);
    pending = null;
    notify(t.squad.manage.undone);
  }

  function removeSelected() {
    const pick = entries.filter((e) => selected.includes(e.character_id));
    const listed = pick.filter((e) => e.status !== "former").map((e) => e.character_id);
    const former = pick.filter((e) => e.status === "former").map((e) => e.character_id);
    // former players are only in the list through their data: deleting it is
    // the only way to remove them (with undo time)
    if (listed.length && former.length) {
      schedule(listed, false).then(() => notify(t.squad.manage.removeFormerHint));
    } else if (former.length) schedule(former, true);
    else schedule(listed, false);
  }

  async function setEnabled(e: SquadEntry, enabled: boolean) {
    const c = config.squad.find((x) => x.id === e.character_id);
    if (!c) return;
    c.enabled = enabled;
    await save();
    await load();
  }

  async function trackAgain(e: SquadEntry) {
    if (full) {
      notify(t.squad.manage.full(MAX), true);
      return;
    }
    if (known(e.character_id)) return;
    config.squad.push({ name: e.name, id: e.character_id, faction_id: e.faction_id ?? undefined, enabled: true, added_at: now() });
    await save();
    notify(t.squad.added(e.name));
    await load();
  }

  async function setAutoDays(v: number) {
    const days = Math.max(0, Math.min(3650, Math.round(Number.isFinite(v) ? v : 0)));
    config.squad_options = { auto_remove_days: days };
    await save();
    await load();
  }

  const sorted = $derived(
    [...rows].sort((a, b) => {
      const x = a[sortKey];
      const y = b[sortKey];
      const c =
        typeof x === "string" || typeof y === "string"
          ? String(x ?? "").localeCompare(String(y ?? ""))
          : Number(x ?? 0) - Number(y ?? 0);
      return desc ? -c : c;
    }),
  );
  function sortBy(k: keyof SquadRow) {
    if (sortKey === k) desc = !desc;
    else {
      sortKey = k;
      desc = k !== "name";
    }
  }
  const known = (id: string) => config.character.some((c) => c.id === id) || config.squad.some((c) => c.id === id);
  const full = $derived(config.squad.length >= MAX);

  async function addByName(e: SubmitEvent) {
    e.preventDefault();
    if (!name.trim() || full) return;
    busy = true;
    try {
      const c = await api.lookupCharacter(name.trim());
      if (known(c.character_id)) notify(t.squad.duplicate, true);
      else {
        config.squad.push({ name: c.name, id: c.character_id, faction_id: c.faction_id, enabled: true, added_at: now() });
        await save();
        name = "";
        notify(t.squad.added(c.name));
      }
    } catch (err) {
      notify(errorText(err), true);
    } finally {
      busy = false;
    }
  }

  async function findOutfit(e: SubmitEvent) {
    e.preventDefault();
    if (!tag.trim()) return;
    busy = true;
    try {
      outfit = await api.outfitMembers(tag.trim());
      picked = [];
    } catch (err) {
      notify(errorText(err), true);
    } finally {
      busy = false;
    }
  }

  async function addPicked() {
    if (!outfit) return;
    const room = MAX - config.squad.length;
    const list = outfit.members.filter((m) => picked.includes(m.character_id) && !known(m.character_id));
    if (list.length > room) {
      notify(t.squad.tooMany(MAX), true);
      return;
    }
    for (const m of list) config.squad.push({ name: m.name, id: m.character_id, faction_id: m.faction_id ?? undefined, enabled: true, added_at: now() });
    await save();
    notify(t.squad.addedN(list.length));
    outfit = null;
  }

  /** The × in the live table: removes from the list with undo, sessions kept
   *  (deleting them is done for formerly tracked players below). */
  function remove(r: SquadRow) {
    schedule([r.character_id], false);
  }

  const COLS: { k: keyof SquadRow; l: string; num?: boolean }[] = [
    { k: "name", l: t.squad.colName },
    { k: "online", l: t.squad.colStatus },
    { k: "class", l: t.classes.class },
    { k: "zone_name", l: t.squad.colLocation },
    { k: "kd", l: "K/D", num: true },
    { k: "kpm", l: "KPM", num: true },
    { k: "hsr", l: "HSR", num: true },
    { k: "kills", l: t.squad.colKills, num: true },
    { k: "deaths", l: t.squad.colDeaths, num: true },
    { k: "revives", l: t.squad.colRevives, num: true },
  ];
  const visible = $derived(onlineOnly ? (outfit?.members ?? []).filter((m) => m.online) : (outfit?.members ?? []));
</script>

<h1>{t.squad.title}</h1>
<p class="muted">{t.squad.intro}</p>

{#if config.squad.length > 0 && !config.overlay.show_squad}
  <p class="hint row">
    {t.squad.overlayOff}
    {#if go}<button class="link" onclick={() => go?.("overlay")}>{t.squad.overlayOffLink}</button>{/if}
  </p>
{/if}

<section class="card">
  {#if rows.length === 0}
    <p class="muted">{t.squad.empty}</p>
  {:else}
    <table class="squad">
      <thead>
        <tr>
          {#each COLS as c (c.k)}
            <th class={{ num: c.num }} aria-sort={sortKey === c.k ? (desc ? "descending" : "ascending") : "none"}>
              <button class="th" onclick={() => sortBy(c.k)}>{c.l}{sortKey === c.k ? (desc ? " ▼" : " ▲") : ""}</button>
            </th>
          {/each}
          <th></th>
        </tr>
      </thead>
      <tbody>
        {#each sorted.filter((r) => !hidden.has(r.character_id)) as r (r.character_id)}
          <tr class={{ own: r.own }}>
            <td>
              <span class="fac" style:background={faction(r.faction_id).color}>{faction(r.faction_id).short}</span>
              {r.name}{#if r.own} <span class="badge">{t.squad.you}</span>{/if}
            </td>
            <td><span class={['dot', { on: r.online }]}></span> {r.online ? t.squad.online : t.squad.offline}</td>
            <td><ClassIcon cls={r.online ? r.class : null} /> {r.online && r.class ? t.classes.short[r.class] : ""}</td>
            <td class="loc">{(r.online && locationLabel(r)) || "–"}</td>
            <td class="num">{num(r.kd, 2)}</td>
            <td class="num">{num(r.kpm, 2)}</td>
            <td class="num">{pct(r.hsr, 0)}</td>
            <td class="num">{r.kills}</td>
            <td class="num">{r.deaths}</td>
            <td class="num">{r.revives}</td>
            <td>{#if !r.own}<button class="mini" onclick={() => remove(r)} aria-label={t.squad.removeAria(r.name)}><Icon name="x" size={14} /></button>{/if}</td>
          </tr>
        {/each}
      </tbody>
    </table>
  {/if}
  <p class="hint small">{t.squad.privacy}</p>
</section>

{#if pending}
  <div class="undo card" role="status">
    <span>{pending.deleteData ? t.squad.manage.pendingDelete(pending.ids.length) : t.squad.manage.pendingRemove(pending.ids.length)}</span>
    <button class="primary" onclick={undo}>{t.squad.manage.undo}</button>
  </div>
{/if}

<section class="card grid manage" aria-labelledby="sq-manage">
  <h3 id="sq-manage">{t.squad.manage.title}</h3>
  <p class="muted small">{t.squad.manage.intro}</p>
  <div class="tools">
    <input type="search" bind:value={query} placeholder={t.squad.manage.search} aria-label={t.squad.manage.search} />
    <label class="field inline">{t.squad.manage.filter}
      <select bind:value={filter}>
        {#each ["all", "active", "paused", "former"] as f (f)}<option value={f}>{t.squad.manage.filters[f]} ({f === "all" ? entries.length - hidden.size : entries.filter((e) => e.status === f && !hidden.has(e.character_id)).length})</option>{/each}
      </select>
    </label>
    <label class="field inline">{t.squad.manage.sort}
      <select bind:value={order}>
        {#each ["name", "last", "sessions"] as k (k)}<option value={k}>{t.squad.manage.sorts[k]}</option>{/each}
      </select>
    </label>
    <span class="spacer"></span>
    <button onclick={removeSelected} disabled={selected.length === 0}>{t.squad.manage.removeSelected(selected.length)}</button>
    <button onclick={() => schedule(formerIds, true)} disabled={formerIds.length === 0} title={t.squad.manage.removeFormerHint}>{t.squad.manage.removeFormer(formerIds.length)}</button>
  </div>
  {#if shownEntries.length === 0}
    <p class="muted">{entries.length ? t.squad.manage.empty : t.squad.empty}</p>
  {:else}
    <table class="squad">
      <thead>
        <tr>
          <th><input type="checkbox" checked={allShownSelected} onchange={(e) => toggleAll(e.currentTarget.checked)} aria-label={t.squad.manage.selectAll} /></th>
          <th>{t.squad.colName}</th>
          <th>{t.squad.colStatus}</th>
          <th class="num">{t.squad.manage.colSessions}</th>
          <th>{t.squad.manage.colLast}</th>
          <th></th>
        </tr>
      </thead>
      <tbody>
        {#each shownEntries as e (e.character_id)}
          <tr class={{ former: e.status === "former" }}>
            <td><input type="checkbox" checked={selected.includes(e.character_id)} onchange={(ev) => toggleSel(e.character_id, ev.currentTarget.checked)} aria-label={t.squad.manage.select(e.name)} /></td>
            <td><span class="fac" style:background={faction(e.faction_id).color}>{faction(e.faction_id).short}</span>{e.name}</td>
            <td><span class="badge st-{e.status}">{t.squad.manage.status[e.status]}</span></td>
            <td class="num">{e.sessions}</td>
            <td>{e.last_seen ? ago(e.last_seen, now()) : t.squad.manage.never}</td>
            <td class="acts">
              {#if e.status === "active"}
                <button class="mini" onclick={() => setEnabled(e, false)} aria-label={t.squad.manage.pauseAria(e.name)}>{t.squad.manage.pause}</button>
              {:else if e.status === "paused"}
                <button class="mini" onclick={() => setEnabled(e, true)} aria-label={t.squad.manage.resumeAria(e.name)}>{t.squad.manage.resume}</button>
              {/if}
              {#if e.status === "former"}
                <button class="mini" onclick={() => trackAgain(e)} disabled={full} aria-label={t.squad.manage.trackAgainAria(e.name)}>{t.squad.manage.trackAgain}</button>
                <button class="mini danger" onclick={() => schedule([e.character_id], true)} aria-label={t.squad.manage.deleteDataAria(e.name, e.sessions)}>{t.squad.manage.deleteData}</button>
              {:else}
                <button class="mini" onclick={() => schedule([e.character_id], false)} aria-label={t.squad.manage.removeAria(e.name)}>{t.squad.manage.remove}</button>
              {/if}
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  {/if}
  <details class="section small">
    <summary>{t.squad.manage.autoTitle}{(config.squad_options?.auto_remove_days ?? 0) > 0 ? ` · ${config.squad_options?.auto_remove_days} ${t.squad.manage.autoDays}` : ""}</summary>
    <label class="row auto">{t.squad.manage.autoLabel}
      <input type="number" min="0" max="3650" step="1" value={config.squad_options?.auto_remove_days ?? 0} onchange={(e) => setAutoDays(Number(e.currentTarget.value))} />
      {t.squad.manage.autoDays}
    </label>
    <p class="muted">{t.squad.manage.autoOff}</p>
  </details>
</section>

<div class="grid cols">
  <section class="card grid">
    <h3>{t.squad.addTitle} <span class="muted">({config.squad.length}/{MAX})</span></h3>
    <form class="row" onsubmit={addByName}>
      <input bind:value={name} placeholder={t.squad.namePlaceholder} aria-label={t.squad.namePlaceholder} maxlength="32" />
      <button type="submit" disabled={busy || full || !inTauri()}>{busy ? t.squad.searching : t.squad.add}</button>
    </form>
  </section>
  <section class="card grid">
    <h3>{t.squad.outfitTitle}</h3>
    <form class="row" onsubmit={findOutfit}>
      <input bind:value={tag} placeholder={t.squad.outfitPlaceholder} aria-label={t.squad.outfitPlaceholder} maxlength="32" />
      <button type="submit" disabled={busy || !inTauri()}>{t.squad.find}</button>
    </form>
    {#if outfit}
      <p class="small"><strong>{outfit.outfit}</strong> · {t.squad.members(outfit.members.length, outfit.members.filter((m) => m.online).length)}</p>
      <label class="check small"><input type="checkbox" bind:checked={onlineOnly} /> {t.squad.onlineOnly}</label>
      <ul class="pick">
        {#each visible.slice(0, 200) as m (m.character_id)}
          <li>
            <label class="check small">
              <input type="checkbox" disabled={known(m.character_id)} checked={picked.includes(m.character_id)} onchange={(e) => (picked = e.currentTarget.checked ? [...picked, m.character_id] : picked.filter((x) => x !== m.character_id))} />
              {m.name} {#if m.online}<span class="dot on"></span>{/if}
            </label>
          </li>
        {/each}
      </ul>
      <button onclick={addPicked} disabled={picked.length === 0}>{t.squad.addPicked(picked.length)}</button>
    {/if}
  </section>
</div>

<style>
  .squad {
    width: 100%;
  }
  .th {
    background: none;
    border: none;
    padding: 0;
    font: inherit;
    color: inherit;
    cursor: pointer;
  }
  tr.own td {
    background: color-mix(in srgb, var(--accent) 12%, transparent);
    font-weight: 600;
  }
  .fac {
    display: inline-block;
    min-width: 2.4em;
    margin-right: 0.4em;
    padding: 0 0.3em;
    border-radius: 4px;
    color: #fff;
    font-size: 0.75rem;
    font-weight: 700;
    text-align: center;
  }
  .dot {
    display: inline-block;
    width: 0.55em;
    height: 0.55em;
    border-radius: 50%;
    background: var(--muted);
  }
  .dot.on {
    background: var(--kill);
  }
  .cols {
    grid-template-columns: 1fr 1fr;
    align-items: start;
    margin-top: var(--s2);
  }
  .row {
    display: flex;
    gap: var(--s1);
  }
  .row input {
    flex: 1;
  }
  .pick {
    list-style: none;
    margin: 0;
    padding: 0;
    max-height: 260px;
    overflow: auto;
    display: grid;
    gap: 2px;
  }
  button.mini {
    padding: 0.1rem 0.45rem;
    font-size: 0.8rem;
  }
  button.mini.danger {
    color: var(--danger);
    border-color: color-mix(in srgb, var(--danger) 50%, transparent);
  }
  .manage {
    margin-top: var(--s2);
  }
  .tools {
    display: flex;
    flex-wrap: wrap;
    gap: var(--s1);
    align-items: end;
  }
  .tools input[type="search"] {
    min-width: 14rem;
  }
  .field.inline {
    display: inline-flex;
    gap: 0.4rem;
    align-items: center;
  }
  .spacer {
    flex: 1;
  }
  .acts {
    display: flex;
    gap: 0.3rem;
    justify-content: flex-end;
  }
  tr.former td {
    color: var(--muted);
  }
  .badge.st-active {
    background: color-mix(in srgb, var(--kill) 22%, transparent);
  }
  .badge.st-paused {
    background: color-mix(in srgb, var(--warn) 22%, transparent);
  }
  .undo {
    position: sticky;
    top: 0;
    z-index: 5;
    display: flex;
    gap: var(--s2);
    align-items: center;
    justify-content: space-between;
    margin-top: var(--s2);
    border-color: var(--accent);
  }
  .auto input {
    width: 5rem;
  }
  @media (max-width: 900px) {
    .cols {
      grid-template-columns: 1fr;
    }
  }
</style>
