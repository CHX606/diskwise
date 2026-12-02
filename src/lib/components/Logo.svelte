<script lang="ts">
  let { size = 22 }: { size?: number } = $props();
</script>

<!-- Three tiles of a treemap: the app in one glance. -->
<svg width={size} height={size} viewBox="0 0 32 32" aria-hidden="true">
  <rect x="2" y="2" width="16" height="28" rx="4" fill="var(--k-video)" />
  <rect x="20" y="2" width="10" height="15" rx="3.5" fill="var(--k-image)" />
  <rect x="20" y="19" width="10" height="11" rx="3.5" fill="var(--k-archive)" />
</svg>
