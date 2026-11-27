<script lang="ts">
  import type { Card } from "$lib/types";

  let {
    card,
    size = "small",
    onclick,
  }: { card: Card; size?: "small" | "large"; onclick?: (card: Card) => void } = $props();

  const rarityColor: Record<Card["rarity"], string> = {
    common: "#9aa0ad",
    rare: "#4fd2ff",
    legendary: "#c06aff",
    golden: "#e8c766",
  };

  const kindIcon: Record<Card["kind"], string> = {
    blessing: "✦",
    curse: "☠",
    gamble: "🎲",
  };
</script>

<button
  type="button"
  class="tile {size}"
  style="--rarity-color: {rarityColor[card.rarity]}"
  onclick={() => onclick?.(card)}
>
  <span class="icon">{kindIcon[card.kind]}</span>
  <span class="name">{card.name}</span>
  {#if size === "large"}
    <span class="desc">{card.description}</span>
  {/if}
  <span class="rarity">{card.rarity}</span>
</button>

<style>
  .tile {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    background: var(--bg-2);
    border: 1px solid var(--rarity-color);
    border-radius: var(--radius-md);
    color: var(--text-0);
    text-align: center;
    box-shadow: 0 0 8px -2px var(--rarity-color);
    transition: transform 0.15s ease, box-shadow 0.2s ease;
  }

  .tile:hover {
    transform: translateY(-2px);
    box-shadow: 0 0 14px -1px var(--rarity-color);
  }

  .tile.small {
    padding: 6px 8px;
    min-width: 72px;
    font-size: 11px;
  }

  .tile.large {
    padding: 16px 14px;
    width: 140px;
    min-height: 160px;
    font-size: 13px;
    justify-content: flex-start;
  }

  .icon {
    font-size: 18px;
  }

  .tile.large .icon {
    font-size: 26px;
  }

  .name {
    font-weight: 700;
  }

  .desc {
    font-size: 11px;
    color: var(--text-1);
    line-height: 1.4;
  }

  .rarity {
    font-size: 9px;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--rarity-color);
    margin-top: auto;
  }
</style>
