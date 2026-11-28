<script lang="ts">
  import type { TeamSlot, AreaState } from "$lib/types";
  import { tierInfo } from "$lib/tierInfo";

  let { team, area, onExpand }: { team: TeamSlot[]; area: AreaState | null; onExpand: () => void } = $props();
</script>

<div class="strip" role="region" aria-label="Compact team and area summary">
  <button class="expand" onclick={onExpand} title="Expand panel" aria-label="Expand dashboard">▸</button>
  <div class="bars">
    {#each team as slot (slot.slotIndex)}
      {#if slot.status !== "empty"}
        {@const pct = slot.hpMax > 0 ? Math.max(0, Math.min(100, (slot.hpCurrent / slot.hpMax) * 100)) : 0}
        {@const info = tierInfo(slot.variantTier)}
        <div class="mini-bar" class:dead={slot.status === "dead"} title="{slot.species} - {pct.toFixed(0)}% HP">
          {#if slot.variantTier !== "none" && slot.status === "alive"}
            <span class="dot {info.cssClass}" style="background:{info.cssClass ? undefined : info.color}"></span>
          {/if}
          <div class="track">
            <div
              class="fill"
              style="width:{pct}%; background:{pct > 50 ? '#6fe08a' : pct > 20 ? '#f0c35e' : '#ff5d7a'}"
            ></div>
          </div>
        </div>
      {/if}
    {/each}
  </div>
  <div class="area-name">{area?.areaName ?? "..."}</div>
</div>

<style>
  .strip {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 10px;
    background: var(--bg-1);
    border-bottom: 1px solid var(--border);
  }

  .expand {
    background: none;
    border: none;
    color: var(--text-2);
    font-size: 14px;
    padding: 0 2px;
  }

  .expand:hover {
    color: var(--text-0);
  }

  .bars {
    display: flex;
    gap: 4px;
    flex: 1;
  }

  .mini-bar {
    position: relative;
    width: 20px;
  }

  .mini-bar.dead {
    opacity: 0.35;
  }

  .dot {
    position: absolute;
    top: -5px;
    right: -1px;
    width: 6px;
    height: 6px;
    border-radius: 50%;
  }

  .track {
    height: 4px;
    border-radius: 2px;
    background: #000000a0;
    overflow: hidden;
  }

  .fill {
    height: 100%;
    transition: width 0.5s ease;
  }

  .area-name {
    font-size: 10px;
    color: var(--text-2);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    max-width: 90px;
  }
</style>
