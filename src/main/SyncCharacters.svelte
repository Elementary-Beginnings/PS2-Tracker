<script lang="ts">
  // Settings → Online sync → My characters: main character and alts of the
  // signed-in member on the stats server. A new alt stays "pending" until an
  // officer confirms it; the main character decides Discord rank and
  // nickname and is the default in the stats. Servers without this feature
  // answer 404: the section is replaced by a short note.
  import { onMount } from "svelte";
  import { t } from "../lib/i18n";
  import { api, errorText, inTauri } from "../lib/api";
  import { faction } from "../lib/format";
  import { canRemove } from "../lib/syncCharacters";
  import type { LinkedCharacter } from "../lib/types";

  let { notify }: { notify: (t: string, e?: boolean) => void } = $props();

  const DEMO: LinkedCharacter[] = [
    { character_id: "1", name: "DemoSoldierTR", faction: 3, outfit_tag: "ELME", main: true, status: "confirmed" },
    { character_id: "2", name: "DemoAltVS", faction: 1, outfit_tag: null, main: false, status: "pending" },
  ];
  /** undefined: loading, null: not offered by the server */
  let list = $state<LinkedCharacter[] | null | undefined>(undefined);
  let error = $state("");
  let name = $state("");
  let busy = $state(false);

  async function run(p: Promise<LinkedCharacter[] | null>, done?: string) {
    busy = true;
    error = "";
    try {
      list = await p;
      if (done) notify(done);
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = false;
    }
  }

  onMount(() => {
    if (!inTauri()) {
      list = DEMO;
      return;
    }
    run(api.syncCharacters());
  });

  async function add(e: SubmitEvent) {
    e.preventDefault();
    const n = name.trim();
    if (!n) return;
    await run(api.syncAddCharacter(n), t.onlineSync.alts.requested(n));
    if (!error) name = "";
  }
  const setMain = (c: LinkedCharacter) => run(api.syncSetMain(c.character_id), t.onlineSync.alts.mainSet(c.name));
  const remove = (c: LinkedCharacter) => run(api.syncRemoveCharacter(c.character_id), t.onlineSync.alts.removed(c.name));
</script>

{#if list === null}
  <p class="small muted">{t.onlineSync.alts.unsupported}</p>
{:else}
  <section class="alts" aria-labelledby="alts-title">
    <h4 id="alts-title">{t.onlineSync.alts.title}</h4>
    <p class="small muted">{t.onlineSync.alts.intro}</p>
    {#if list === undefined}
      <p class="small muted" role="status">{t.onlineSync.alts.loading}</p>
    {:else if list.length === 0}
      <p class="small muted">{t.onlineSync.noCharacters}</p>
    {:else}
      <ul>
        {#each list as c (c.character_id)}
          {const f = $derived(faction(c.faction))}
          {const why = $derived(canRemove(list, c))}
          <li>
            <span class="fac" style:background={f.color}>{f.short}</span>
            <span class="name">{c.name || c.character_id}{#if c.outfit_tag} <span class="muted">[{c.outfit_tag}]</span>{/if}</span>
            {#if c.main}<span class="badge main">{t.onlineSync.alts.main}</span>{/if}
            <span class="badge st-{c.status}">{t.onlineSync.alts.status[c.status] ?? c.status}</span>
            <span class="spacer"></span>
            {#if !c.main && c.status === "confirmed"}
              <button class="mini" disabled={busy} onclick={() => setMain(c)}>{t.onlineSync.alts.setMain}</button>
            {/if}
            <span title={why ?? ""}>
              <button class="mini" disabled={busy || why !== null} onclick={() => remove(c)} aria-label={t.onlineSync.alts.removeAria(c.name)}
                >{c.status === "pending" ? t.onlineSync.alts.withdraw : t.onlineSync.alts.remove}</button
              >
            </span>
          </li>
        {/each}
      </ul>
    {/if}
    <form class="row" onsubmit={add}>
      <input bind:value={name} placeholder={t.onlineSync.alts.namePlaceholder} aria-label={t.onlineSync.alts.namePlaceholder} maxlength="32" />
      <button type="submit" disabled={busy || !name.trim()}>{t.onlineSync.alts.add}</button>
    </form>
    <p class="small muted">{t.onlineSync.alts.uploadHint}</p>
    {#if error}<p class="hint small warn" role="alert">{error}</p>{/if}
  </section>
{/if}

<style>
  .alts {
    display: grid;
    gap: var(--s1);
  }
  h4 {
    margin: 0;
  }
  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 4px;
  }
  li {
    display: flex;
    gap: var(--s1);
    align-items: center;
    padding: 4px 0;
    border-bottom: 1px solid var(--line);
  }
  .fac {
    min-width: 2.4em;
    padding: 0 0.3em;
    border-radius: 4px;
    color: #fff;
    font-size: 0.75rem;
    font-weight: 700;
    text-align: center;
  }
  .spacer {
    flex: 1;
  }
  .badge.main {
    background: var(--accent);
    color: var(--accent-ink);
  }
  .badge.st-confirmed {
    background: color-mix(in srgb, var(--kill) 22%, transparent);
  }
  .badge.st-pending {
    background: color-mix(in srgb, var(--warn) 25%, transparent);
  }
  .badge.st-rejected {
    background: color-mix(in srgb, var(--danger) 22%, transparent);
  }
  .row {
    display: flex;
    gap: var(--s1);
  }
  .row input {
    flex: 1;
  }
  .warn {
    color: var(--warn, #e9b949);
  }
</style>
