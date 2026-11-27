<script lang="ts">
  import { spriteUrl } from "$lib/pokeSprites";

  let {
    species,
    size = 28,
    grayscale = false,
    glowColor = null,
  }: { species: string | null | undefined; size?: number; grayscale?: boolean; glowColor?: string | null } =
    $props();

  let url = $state<string | null>(null);
  let failed = $state(false);

  $effect(() => {
    url = null;
    failed = false;
    const target = species;
    spriteUrl(target).then((resolved) => {
      if (target === species) url = resolved;
    });
  });
</script>

<div
  class="sprite-frame"
  class:grayscale
  style="width:{size}px; height:{size}px; {glowColor ? `--glow: ${glowColor};` : ''}"
>
  {#if url && !failed}
    <img src={url} alt={species ?? "Unknown"} onerror={() => (failed = true)} draggable="false" />
  {:else}
    <svg class="fallback" viewBox="0 0 24 24" fill="none">
      <circle cx="12" cy="12" r="10" stroke="currentColor" stroke-width="1.5" />
      <path d="M2 12h20" stroke="currentColor" stroke-width="1.5" />
      <circle cx="12" cy="12" r="3" fill="currentColor" />
    </svg>
  {/if}
</div>

<style>
  .sprite-frame {
    position: relative;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
    border-radius: var(--radius-sm);
    background: #000000a0;
  }

  .sprite-frame.grayscale {
    filter: grayscale(1) brightness(0.7);
  }

  img {
    width: 100%;
    height: 100%;
    object-fit: contain;
    image-rendering: pixelated;
    filter: drop-shadow(0 0 4px var(--glow, transparent));
  }

  .fallback {
    width: 65%;
    height: 65%;
    color: var(--text-2);
  }
</style>
