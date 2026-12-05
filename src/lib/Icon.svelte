<script lang="ts">
  import { icons, type IconName } from "./icons";

  /** Decorative line icon (Lucide, see icons.ts); the text next to it carries the meaning. */
  let { name, size = 16 }: { name: IconName; size?: number } = $props();
</script>

<svg
  class="icon"
  width={size}
  height={size}
  viewBox="0 0 24 24"
  fill="none"
  stroke="currentColor"
  stroke-width="2"
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"
  focusable="false"
>
  <!-- constant markup from icons.ts, never user data -->
  {@html icons[name]}
</svg>

<style>
  .icon {
    flex: none;
    display: inline-block;
    vertical-align: -0.15em;
  }
</style>
