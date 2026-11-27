<script lang="ts">
  import { fade, scale } from "svelte/transition";
  import type { Card, DraftChoice } from "$lib/types";
  import CardTile from "./CardTile.svelte";
  import { pickDraftCard } from "$lib/stores/appStore";

  let { choice, onResolved }: { choice: DraftChoice; onResolved: () => void } = $props();

  let picking = $state(false);

  async function pick(card: Card) {
    if (picking) return;
    picking = true;
    try {
      await pickDraftCard(card.id);
    } finally {
      onResolved();
    }
  }
</script>

<div class="overlay" transition:fade={{ duration: 150 }}>
  <div class="heading">
    <h2>Choose your card</h2>
    <p>Badge earned - pick 1 of {choice.cards.length}{choice.cards.length === 4 ? " (golden run bonus)" : ""}</p>
  </div>
  <div class="cards">
    {#each choice.cards as card, i (card.id)}
      <div transition:scale={{ duration: 220, delay: i * 60, start: 0.85 }}>
        <CardTile {card} size="large" onclick={pick} />
      </div>
    {/each}
  </div>
</div>

<style>
  .overlay {
    position: absolute;
    inset: 0;
    z-index: 40;
    background: #05050ae8;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 20px;
    padding: 20px;
    overflow-y: auto;
  }

  .heading {
    text-align: center;
  }

  h2 {
    margin: 0 0 4px;
    font-size: 16px;
  }

  p {
    margin: 0;
    font-size: 11px;
    color: var(--text-2);
  }

  .cards {
    display: flex;
    flex-wrap: wrap;
    gap: 12px;
    justify-content: center;
  }
</style>
