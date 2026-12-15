<script lang="ts">
  import { ICON_PATHS, type IconName } from "./paths";

  let {
    name,
    size = 16,
    strokeWidth = 1.75,
    filled = false,
    class: className = "",
  }: {
    name: IconName | string;
    size?: number;
    strokeWidth?: number;
    filled?: boolean;
    class?: string;
  } = $props();

  const paths = $derived(ICON_PATHS[name as IconName] || ICON_PATHS["circle-x"]);
  const isFilledStar = $derived(filled && name === "star");
</script>

<svg
  class="qb-icon {className}"
  width={size}
  height={size}
  viewBox="0 0 24 24"
  fill={isFilledStar ? "currentColor" : "none"}
  stroke={isFilledStar ? "currentColor" : "currentColor"}
  stroke-width={isFilledStar ? 0 : strokeWidth}
  stroke-linecap="round"
  stroke-linejoin="round"
  aria-hidden="true"
  focusable="false"
>
  {#each paths as d}
    <path {d} />
  {/each}
</svg>

<style>
  .qb-icon {
    display: block;
    flex-shrink: 0;
  }
</style>
