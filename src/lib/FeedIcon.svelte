<!--
  Symbol of a kill feed row (live page, overlay): an own line symbol in the
  row's colour – weapon for kills, skull for deaths, vehicle for vehicle rows.
  With "weapon pictures" on, kills show the picture of the weapon used
  (Census, cached by the backend) as a silhouette in the same colour; until it
  is there, or without one, the line symbol stays.
-->
<script lang="ts">
  import Icon from "./Icon.svelte";
  import { WEAPON_KINDS, feedSymbol, loadWeaponIcon, weaponIcons } from "./weaponIcons";

  let { kind, weaponId = 0, images = true, label = "" }: { kind: string; weaponId?: number; images?: boolean; label?: string } = $props();
  const wanted = $derived(images && WEAPON_KINDS.has(kind) && weaponId > 0);
  $effect(() => {
    if (wanted) loadWeaponIcon(weaponId);
  });
  const pic = $derived(wanted ? ($weaponIcons[weaponId] ?? null) : null);
</script>

{#if pic}
  <span class="pic" role="img" aria-label={label} title={label || undefined} style:--icon={`url("${pic}")`}></span>
{:else}
  <span class="sym" title={label || undefined}><Icon name={feedSymbol(kind)} size={14} /></span>
{/if}

<style>
  .sym {
    display: inline-flex;
    width: 1.2em;
    justify-content: center;
  }
  .sym :global(.icon) {
    width: 1em;
    height: 1em;
  }
  /* the picture (light on transparent) as a mask: it takes the row colour */
  .pic {
    display: inline-block;
    width: 1.6em;
    height: 1em;
    vertical-align: -0.15em;
    background: currentColor;
    -webkit-mask: var(--icon) center / contain no-repeat;
    mask: var(--icon) center / contain no-repeat;
  }
</style>
