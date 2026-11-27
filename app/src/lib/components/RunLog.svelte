<script lang="ts">
  import { flip } from "svelte/animate";
  import type { LogEntry } from "$lib/types";

  let { entries }: { entries: LogEntry[] } = $props();

  const kindIcon: Record<LogEntry["kind"], string> = {
    catch: "🟣",
    badge: "🏅",
    death: "🪦",
    event: "⚡",
    info: "·",
  };

  function timeOnly(iso: string): string {
    const match = iso.match(/T(\d{2}:\d{2}:\d{2})/);
    return match ? match[1] : iso;
  }
</script>

<section class="log">
  <h2>Run Log</h2>
  <div class="feed">
    {#each entries as entry (entry.timestamp + entry.message)}
      <div class="entry kind-{entry.kind}" animate:flip={{ duration: 200 }}>
        <span class="icon">{kindIcon[entry.kind]}</span>
        <span class="message">{entry.message}</span>
        <span class="time">{timeOnly(entry.timestamp)}</span>
      </div>
    {:else}
      <p class="empty">Nothing logged yet.</p>
    {/each}
  </div>
</section>

<style>
  .log {
    padding: 10px 14px;
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
  }

  h2 {
    margin: 0 0 8px;
    font-size: 11px;
    text-transform: uppercase;
    letter-spacing: 0.08em;
    color: var(--text-2);
  }

  .feed {
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 4px;
    flex: 1;
    min-height: 0;
  }

  .entry {
    display: flex;
    align-items: baseline;
    gap: 6px;
    font-size: 11px;
    padding: 4px 6px;
    border-radius: var(--radius-sm);
    background: var(--bg-2);
  }

  .entry.kind-death {
    border-left: 2px solid var(--danger);
  }

  .entry.kind-catch {
    border-left: 2px solid var(--tier-stormborn);
  }

  .entry.kind-badge {
    border-left: 2px solid var(--gold);
  }

  .icon {
    flex-shrink: 0;
  }

  .message {
    flex: 1;
    color: var(--text-1);
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .time {
    flex-shrink: 0;
    font-size: 9px;
    color: var(--text-2);
    font-family: "SF Mono", ui-monospace, monospace;
  }

  .empty {
    margin: 0;
    font-size: 11px;
    color: var(--text-2);
  }
</style>
