<script lang="ts">
  import { panel } from "../store.svelte";
</script>

{#if panel.toast}
  <div
    id="toast"
    class="toast"
    class:error={panel.toast.error}
    role="status"
    aria-live="polite"
    data-testid="toast"
  >
    {panel.toast.message}
  </div>
{/if}

<style>
  .toast {
    position: fixed;
    left: 8px;
    right: 8px;
    bottom: 36px;
    z-index: 20;
    max-height: 3.2em;
    overflow: hidden;
    padding: 6px 8px;
    border-radius: 6px;
    border: 1px solid var(--line);
    background: rgba(22, 25, 34, 0.92);
    color: var(--text);
    font-size: var(--fs-md);
    line-height: 1.35;
    pointer-events: none;
    box-shadow: 0 4px 14px rgba(0, 0, 0, 0.28);
  }
  .toast.error {
    border-color: #f87171;
  }
</style>
