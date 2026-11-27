<script lang="ts">
  import type { TeamSlot } from "$lib/types";
  import { tierInfo } from "$lib/tierInfo";
  import { speciesDisplayName } from "$lib/pokeSprites";
  import SpeciesSprite from "./SpeciesSprite.svelte";

  let { slot, compact = false }: { slot: TeamSlot; compact?: boolean } = $props();

  const info = $derived(tierInfo(slot.variantTier));
  const hpPct = $derived(slot.hpMax > 0 ? Math.max(0, Math.min(100, (slot.hpCurrent / slot.hpMax) * 100)) : 0);
  const hpColor = $derived(hpPct > 50 ? "#6fe08a" : hpPct > 20 ? "#f0c35e" : "#ff5d7a");
  const isDead = $derived(slot.status === "dead");
  const isEmpty = $derived(slot.status === "empty");

  // The live bridge only has a national dex number (e.g. "501"), not a name -
  // resolve the real name async; debug/mock data is already a name and just
  // passes through unchanged.
  let resolvedSpeciesName = $state<string | null>(null);
  $effect(() => {
    const species = slot.species;
    resolvedSpeciesName = species;
    speciesDisplayName(species).then((name) => {
      if (species === slot.species) resolvedSpeciesName = name;
    });
  });

  const displayName = $derived(slot.nickname || resolvedSpeciesName || "---");
</script>

{#if isEmpty}
  <div class="slot empty" class:compact>
    <span class="empty-label">Empty slot</span>
  </div>
{:else}
  <div
    class="slot {info.cssClass}"
    class:compact
    class:dead={isDead}
    title="{displayName}{resolvedSpeciesName && slot.nickname ? ` (${resolvedSpeciesName})` : ''} - Lv. {slot.level}{slot.variantTier !== 'none' ? ' - ' + info.label : ''}"
  >
    <div class="row-top">
      <SpeciesSprite
        species={slot.species}
        size={compact ? 20 : 26}
        grayscale={isDead}
        glowColor={slot.variantTier !== "none" ? info.color : null}
      />
      <span class="name">
        {#if isDead}<span class="gravestone">🪦</span>{/if}
        {displayName}
      </span>
      <span class="level">Lv{slot.level}</span>
    </div>
    {#if !compact}
      <div class="row-sub">
        <span class="species">{resolvedSpeciesName}</span>
        {#if slot.variantTier !== "none"}
          <span class="tier-dot {info.cssClass}" style="background:{info.cssClass ? undefined : info.color}"></span>
          <span class="tier-label" style="color:{info.color}">{info.label}</span>
        {/if}
      </div>
    {/if}
    <div class="hp-track">
      <div class="hp-fill" style="width:{hpPct}%; background:{hpColor};"></div>
    </div>
    {#if !compact}
      <div class="hp-numbers">{slot.hpCurrent} / {slot.hpMax}</div>
    {/if}
  </div>
{/if}

<style>
  .slot {
    position: relative;
    border: 1px solid var(--border);
    background: var(--bg-2);
    border-radius: var(--radius-md);
    padding: 8px 10px;
    display: flex;
    flex-direction: column;
    gap: 4px;
    transition: background 0.3s, border-color 0.3s;
  }

  .slot.compact {
    padding: 5px 8px;
    gap: 2px;
  }

  .slot.empty {
    border-style: dashed;
    border-color: var(--border);
    background: transparent;
    align-items: center;
    justify-content: center;
    min-height: 40px;
    color: var(--text-2);
  }

  .empty-label {
    font-size: 11px;
    letter-spacing: 0.02em;
  }

  .slot.dead {
    filter: grayscale(0.85) brightness(0.65);
    background: #15151d;
  }

  .row-top {
    display: flex;
    align-items: center;
    gap: 6px;
    font-weight: 600;
    font-size: 13px;
  }

  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .gravestone {
    margin-right: 3px;
  }

  .level {
    font-size: 11px;
    color: var(--text-2);
    font-weight: 500;
  }

  .row-sub {
    display: flex;
    align-items: center;
    gap: 5px;
    font-size: 11px;
    color: var(--text-2);
  }

  .species {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .tier-label {
    font-weight: 600;
    font-size: 10px;
    text-transform: uppercase;
    letter-spacing: 0.03em;
  }

  .hp-track {
    height: 5px;
    border-radius: 3px;
    background: #000000a0;
    overflow: hidden;
  }

  .hp-fill {
    height: 100%;
    border-radius: 3px;
    transition: width 0.5s cubic-bezier(0.22, 1, 0.36, 1), background 0.4s;
  }

  .hp-numbers {
    font-size: 10px;
    color: var(--text-2);
    text-align: right;
  }
</style>
