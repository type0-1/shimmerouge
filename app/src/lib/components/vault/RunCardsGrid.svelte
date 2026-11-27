<script lang="ts">
  import type { VaultData } from "$lib/types";

  let { cards }: { cards: VaultData["runCards"] } = $props();
</script>

<section class="runs">
  <h2>Run Cards</h2>
  {#if cards.length === 0}
    <p class="empty">No completed runs yet.</p>
  {:else}
    <div class="grid">
      {#each cards as card (card.runNumber)}
        <div class="card card-{card.bordered}">
          <span class="run-number">Run #{card.runNumber}</span>
          <span class="border-label">{card.bordered}</span>
        </div>
      {/each}
    </div>
  {/if}
</section>

<style>
  .runs {
    margin-bottom: 24px;
  }

  h2 {
    font-size: 13px;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--text-2);
    margin: 0 0 10px;
  }

  .empty {
    font-size: 12px;
    color: var(--text-2);
  }

  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(120px, 1fr));
    gap: 10px;
  }

  .card {
    height: 76px;
    border-radius: var(--radius-md);
    background: var(--bg-2);
    border: 3px solid var(--border);
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 2px;
  }

  .card-gold {
    border-color: var(--gold);
    box-shadow: 0 0 16px -2px var(--gold);
  }

  .card-cracked {
    border-color: #5a5a5a;
    border-style: dashed;
    opacity: 0.75;
  }

  .run-number {
    font-weight: 700;
    font-size: 12px;
  }

  .border-label {
    font-size: 9px;
    text-transform: uppercase;
    color: var(--text-2);
  }
</style>
