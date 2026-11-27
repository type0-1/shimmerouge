<script lang="ts">
  import { fade, fly } from "svelte/transition";
  import type { RunSummary } from "$lib/types";
  import TeamSlotCard from "./TeamSlotCard.svelte";

  let { summary, onDismiss }: { summary: RunSummary; onDismiss: () => void } = $props();

  const borderClass: Record<string, string> = {
    gold: "border-gold",
    cracked: "border-cracked",
    normal: "border-normal",
  };
</script>

<div class="overlay" transition:fade={{ duration: 180 }}>
  <div class="content" in:fly={{ y: 24, duration: 260 }}>
    <h2>Run Over</h2>

    <div class="vault-card {borderClass[summary.vaultCard.bordered]}">
      <span class="vc-run">Run #{summary.vaultCard.runNumber}</span>
      <span class="vc-border-label">{summary.vaultCard.bordered} card</span>
    </div>

    <div class="currency">Currency earned: <strong>◆ {summary.currencyEarned.toLocaleString()}</strong></div>

    <h3>Final Team</h3>
    <div class="team-grid">
      {#each summary.finalTeam as slot (slot.slotIndex)}
        <TeamSlotCard {slot} compact />
      {/each}
    </div>

    <h3>Highlights</h3>
    <div class="highlights">
      {#each summary.highlights as h (h.timestamp + h.message)}
        <div class="highlight">{h.message}</div>
      {:else}
        <div class="highlight muted">No highlights recorded.</div>
      {/each}
    </div>

    <button class="restart" onclick={onDismiss}>Start Over</button>
  </div>
</div>

<style>
  .overlay {
    position: absolute;
    inset: 0;
    z-index: 50;
    background: var(--bg-0);
    overflow-y: auto;
  }

  .content {
    padding: 20px 16px 28px;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 10px;
    text-align: center;
  }

  h2 {
    margin: 0;
    font-size: 18px;
  }

  h3 {
    margin: 10px 0 2px;
    font-size: 11px;
    text-transform: uppercase;
    letter-spacing: 0.08em;
    color: var(--text-2);
    align-self: flex-start;
  }

  .vault-card {
    width: 160px;
    height: 100px;
    border-radius: var(--radius-md);
    display: flex;
    flex-direction: column;
    justify-content: center;
    align-items: center;
    gap: 4px;
    background: var(--bg-2);
    border: 3px solid var(--border);
  }

  .vault-card.border-gold {
    border-color: var(--gold);
    box-shadow: 0 0 18px -2px var(--gold);
  }

  .vault-card.border-cracked {
    border-color: #5a5a5a;
    border-style: dashed;
    opacity: 0.8;
  }

  .vc-run {
    font-weight: 700;
    font-size: 14px;
  }

  .vc-border-label {
    font-size: 10px;
    text-transform: uppercase;
    color: var(--text-2);
  }

  .currency {
    font-size: 13px;
    color: var(--text-1);
  }

  .team-grid {
    width: 100%;
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 6px;
  }

  .highlights {
    width: 100%;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .highlight {
    font-size: 11px;
    text-align: left;
    background: var(--bg-2);
    border-radius: var(--radius-sm);
    padding: 5px 8px;
    color: var(--text-1);
  }

  .highlight.muted {
    color: var(--text-2);
  }

  .restart {
    margin-top: 16px;
    background: var(--accent);
    color: #0a0a14;
    border: none;
    font-weight: 700;
    border-radius: var(--radius-sm);
    padding: 10px 24px;
    font-size: 13px;
  }

  .restart:hover {
    filter: brightness(1.1);
  }
</style>
