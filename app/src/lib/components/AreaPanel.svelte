<script lang="ts">
  import type { AreaState } from "$lib/types";

  let { area }: { area: AreaState | null } = $props();
</script>

<section class="area">
  <h2>Current Area</h2>
  {#if area}
    <div class="name-row">
      <span class="name">{area.areaName}</span>
      <span class="encounter-flag" class:used={area.encounterUsed}>
        {area.encounterUsed ? "Encounter used" : "Encounter available"}
      </span>
    </div>
    {#if area.activeEvent}
      <div class="event">
        <span class="event-name">⚡ {area.activeEvent.name}</span>
        <span class="event-desc">{area.activeEvent.description}</span>
      </div>
    {/if}
  {:else}
    <p class="empty">No area data yet.</p>
  {/if}
</section>

<style>
  .area {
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

  .name-row {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
  }

  .name {
    font-weight: 600;
    font-size: 13px;
  }

  .encounter-flag {
    font-size: 10px;
    color: #6fe08a;
  }

  .encounter-flag.used {
    color: var(--text-2);
  }

  .event {
    margin-top: 6px;
    background: var(--bg-2);
    border: 1px solid var(--border);
    border-left: 3px solid var(--accent);
    border-radius: var(--radius-sm);
    padding: 6px 8px;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .event-name {
    font-size: 11px;
    font-weight: 600;
    color: var(--accent);
  }

  .event-desc {
    font-size: 11px;
    color: var(--text-1);
  }

  .empty {
    margin: 0;
    font-size: 11px;
    color: var(--text-2);
  }
</style>
