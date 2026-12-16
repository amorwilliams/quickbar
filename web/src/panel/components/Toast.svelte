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
    padding: 7px 10px;
    border-radius: var(--radius-md);
    border: 1px solid var(--line);
    background: var(--surface-2);
    color: var(--text);
    font-size: var(--fs-md);
    line-height: 1.35;
    pointer-events: none;
    box-shadow: var(--shadow-pop);
    animation: toast-in var(--dur) var(--ease-out);
  }
  .toast.error {
    border-color: rgba(248, 113, 113, 0.45);
    color: #fecaca;
  }
  @keyframes toast-in {
    from {
      opacity: 0;
      transform: translateY(6px);
    }
    to {
      opacity: 1;
      transform: none;
    }
  }
</style>
