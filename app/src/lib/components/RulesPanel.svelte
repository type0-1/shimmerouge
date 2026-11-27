<script lang="ts">
  import { fade, scale } from "svelte/transition";
  import type { ActiveRules, Card } from "$lib/types";
  import CardTile from "./CardTile.svelte";

  let { rules }: { rules: ActiveRules } = $props();

  let selected = $state<Card | null>(null);

  const kindIcon: Record<Card["kind"], string> = { blessing: "✦", curse: "☠", gamble: "🎲" };
</script>

<section class="rules">
  <div class="row-head">
    <h2>Active Cards</h2>
    <div class="pills">
      <span class="pill">Lv cap {rules.levelCap}</span>
      <span class="pill" class:strikes={rules.strikes > 0}>Strikes {rules.strikes}</span>
    </div>
  </div>
  {#if rules.draftedCards.length === 0}
    <p class="empty">No cards drafted yet.</p>
  {:else}
    <div class="cards">
      {#each rules.draftedCards as card (card.id)}
        <CardTile {card} onclick={(c) => (selected = c)} />
      {/each}
    </div>
  {/if}
</section>

{#if selected}
  <div
    class="backdrop"
    role="button"
    tabindex="0"
    transition:fade={{ duration: 120 }}
    onclick={() => (selected = null)}
    onkeydown={(e) => (e.key === "Enter" || e.key === " " || e.key === "Escape") && (selected = null)}
  >
    <div
      class="popover"
      role="dialog"
      aria-modal="true"
      aria-label={selected.name}
      tabindex="-1"
      transition:scale={{ duration: 160, start: 0.9 }}
      onclick={(e) => e.stopPropagation()}
      onkeydown={(e) => e.stopPropagation()}
    >
      <div class="pop-icon">{kindIcon[selected.kind]}</div>
      <h3>{selected.name}</h3>
      <p class="pop-desc">{selected.description}</p>
      <div class="pop-meta">
        <span class="tag">{selected.kind}</span>
        <span class="tag">{selected.rarity}</span>
      </div>
      <button class="close" onclick={() => (selected = null)}>Close</button>
    </div>
  </div>
{/if}

<style>
  .rules {
    padding: 10px 14px;
    border-bottom: 1px solid var(--border);
  }

  .row-head {
    display: flex;
    justify-content: space-between;
    align-items: center;
    margin-bottom: 8px;
  }

  h2 {
    margin: 0;
    font-size: 11px;
    text-transform: uppercase;
    letter-spacing: 0.08em;
    color: var(--text-2);
  }

  .pills {
    display: flex;
    gap: 6px;
  }

  .pill {
    font-size: 10px;
    padding: 2px 8px;
    border-radius: 999px;
    background: var(--bg-3);
    color: var(--text-1);
    border: 1px solid var(--border);
  }

  .pill.strikes {
    color: var(--danger);
    border-color: var(--danger);
  }

  .empty {
    margin: 0;
    font-size: 11px;
    color: var(--text-2);
  }

  .cards {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
  }

  .backdrop {
    position: fixed;
    inset: 0;
    background: rgba(5, 5, 10, 0.75);
    display: flex;
    align-items: center;
    justify-content: center;
    z-index: 50;
  }

  .popover {
    background: var(--bg-2);
    border: 1px solid var(--border);
    border-radius: var(--radius-lg);
    padding: 20px;
    width: 240px;
    text-align: center;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
  }

  .pop-icon {
    font-size: 28px;
  }

  h3 {
    margin: 0;
  }

  .pop-desc {
    margin: 0;
    font-size: 12px;
    color: var(--text-1);
    line-height: 1.5;
  }

  .pop-meta {
    display: flex;
    gap: 6px;
  }

  .tag {
    font-size: 10px;
    text-transform: uppercase;
    padding: 2px 8px;
    border-radius: 999px;
    border: 1px solid var(--border);
    color: var(--text-2);
  }

  .close {
    margin-top: 6px;
    background: var(--bg-3);
    border: 1px solid var(--border);
    color: var(--text-0);
    border-radius: var(--radius-sm);
    padding: 5px 16px;
    font-size: 12px;
  }

  .close:hover {
    border-color: var(--accent);
  }
</style>
