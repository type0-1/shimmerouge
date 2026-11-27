<script lang="ts">
  import type { TeamSlot } from "$lib/types";
  import TeamSlotCard from "./TeamSlotCard.svelte";

  let { team }: { team: TeamSlot[] } = $props();
</script>

<section class="team">
  <h2>Team</h2>
  <div class="grid">
    {#each team as slot (slot.slotIndex)}
      <TeamSlotCard {slot} />
    {/each}
  </div>
</section>

<style>
  .team {
    padding: 10px 14px;
    border-bottom: 1px solid var(--border);
  }

  h2 {
    margin: 0 0 8px;
    font-size: 11px;
    text-transform: uppercase;
    letter-spacing: 0.08em;
    color: var(--text-2);
  }

  .grid {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 6px;
  }
</style>
