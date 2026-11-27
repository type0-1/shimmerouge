<script lang="ts">
  import { onMount, onDestroy } from "svelte";
  import { fly, fade } from "svelte/transition";
  import type { VariantReveal } from "$lib/types";
  import { tierInfo } from "$lib/tierInfo";
  import SpeciesSprite from "./SpeciesSprite.svelte";

  let { reveal, onDismiss }: { reveal: VariantReveal; onDismiss: () => void } = $props();

  const info = $derived(tierInfo(reveal.tier));

  let phase = $state<"sparkle" | "flash" | "card">("sparkle");
  const timers: ReturnType<typeof setTimeout>[] = [];

  onMount(() => {
    timers.push(setTimeout(() => (phase = "flash"), 650));
    timers.push(setTimeout(() => (phase = "card"), 950));
    timers.push(setTimeout(() => onDismiss(), 4800));
  });

  onDestroy(() => timers.forEach(clearTimeout));

  const sparkles = Array.from({ length: 14 }, (_, i) => i);
</script>

<div class="overlay" style="--tier-color: {info.color}" transition:fade={{ duration: 150 }}>
  {#if phase === "sparkle"}
    <div class="sparkle-field">
      {#each sparkles as i}
        <span
          class="spark"
          style="--d: {i}; left: {10 + ((i * 37) % 80)}%; top: {8 + ((i * 53) % 84)}%; animation-delay: {i * 40}ms"
        >✦</span>
      {/each}
    </div>
  {/if}

  {#if phase === "flash" || phase === "card"}
    <div class="flash" class:settled={phase === "card"}></div>
  {/if}

  {#if phase === "card"}
    <div class="card {info.cssClass}" in:fly={{ y: 40, duration: 380, opacity: 0 }}>
      <SpeciesSprite species={reveal.species} size={96} glowColor={info.color} />
      <div class="tier-name" style="color: {info.color}">{info.label}</div>
      <div class="odds">{reveal.odds}</div>
      <div class="species">{reveal.species}</div>
      <button class="dismiss" onclick={onDismiss}>Tap to continue</button>
    </div>
  {/if}
</div>

<style>
  .overlay {
    position: absolute;
    inset: 0;
    z-index: 40;
    background: #05050a;
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
  }

  .sparkle-field {
    position: absolute;
    inset: 0;
  }

  .spark {
    position: absolute;
    color: #fff;
    font-size: 14px;
    opacity: 0;
    animation: spark-pop 0.6s ease-out forwards;
  }

  @keyframes spark-pop {
    0% { opacity: 0; transform: scale(0.3) rotate(0deg); }
    40% { opacity: 1; transform: scale(1.2) rotate(90deg); }
    100% { opacity: 0; transform: scale(0.6) rotate(180deg); }
  }

  .flash {
    position: absolute;
    inset: 0;
    background: var(--tier-color);
    animation: flash-pulse 0.3s ease-out 2;
  }

  .flash.settled {
    animation: none;
    background: radial-gradient(circle at 50% 40%, color-mix(in srgb, var(--tier-color) 35%, #05050a), #05050a 72%);
  }

  @keyframes flash-pulse {
    0%, 100% { opacity: 0; }
    50% { opacity: 0.85; }
  }

  .card {
    position: relative;
    z-index: 1;
    background: var(--bg-2);
    border: 2px solid var(--tier-color);
    box-shadow: 0 0 30px -4px var(--tier-color);
    border-radius: var(--radius-lg);
    padding: 24px 28px;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    text-align: center;
  }

  .tier-name {
    font-size: 22px;
    font-weight: 800;
    letter-spacing: 0.04em;
    text-transform: uppercase;
  }

  .odds {
    font-size: 12px;
    color: var(--text-2);
    font-family: "SF Mono", ui-monospace, monospace;
  }

  .species {
    font-size: 15px;
    font-weight: 600;
    margin-top: 6px;
  }

  .dismiss {
    margin-top: 14px;
    background: transparent;
    border: 1px solid var(--border);
    color: var(--text-1);
    border-radius: var(--radius-sm);
    padding: 5px 14px;
    font-size: 11px;
  }

  .dismiss:hover {
    border-color: var(--tier-color);
    color: var(--text-0);
  }
</style>
