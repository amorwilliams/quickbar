<script lang="ts">
  let {
    size = 14,
  }: {
    size?: number;
  } = $props();
</script>

<svg
  class="brand-mark"
  width={size}
  height={size}
  viewBox="0 0 16 16"
  aria-hidden="true"
  focusable="false"
>
  <defs>
    <linearGradient id="qbBrandGrad" x1="0" y1="0" x2="1" y2="1">
      <stop offset="0%" stop-color="#5b8cff" />
      <stop offset="100%" stop-color="#8b5cf6" />
    </linearGradient>
  </defs>
  <rect width="16" height="16" rx="3.5" fill="url(#qbBrandGrad)" />
  <rect x="3.1" y="3.1" width="4" height="4" rx="0.9" fill="#fff" opacity="0.95" />
  <rect x="8.9" y="3.1" width="4" height="4" rx="0.9" fill="#fff" opacity="0.95" />
  <rect x="3.1" y="8.9" width="4" height="4" rx="0.9" fill="#fff" opacity="0.95" />
  <rect x="8.9" y="8.9" width="4" height="4" rx="0.9" fill="#fff" opacity="0.95" />
</svg>

<style>
  .brand-mark {
    display: block;
    flex-shrink: 0;
    border-radius: var(--radius-xs);
  }
</style>
