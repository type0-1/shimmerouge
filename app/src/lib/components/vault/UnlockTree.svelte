<script lang="ts">
  import type { VaultData } from "$lib/types";

  let { unlocks }: { unlocks: VaultData["unlocks"] } = $props();
</script>

<section class="unlocks">
  <h2>Unlock Tree</h2>
  <ul>
    {#each unlocks as u (u.id)}
      <li class:locked={!u.unlocked}>
        <span class="status">{u.unlocked ? "🔓" : "🔒"}</span>
        <span class="name">{u.name}</span>
        <span class="cost">◆ {u.cost}</span>
      </li>
    {/each}
  </ul>
</section>

<style>
  .unlocks {
    margin-bottom: 24px;
  }

  h2 {
    font-size: 13px;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--text-2);
    margin: 0 0 10px;
  }

  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  li {
    display: flex;
    align-items: center;
    gap: 8px;
    background: var(--bg-2);
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    padding: 7px 10px;
    font-size: 12px;
  }

  li.locked {
    opacity: 0.6;
  }

  .name {
    flex: 1;
  }

  .cost {
    color: var(--text-2);
    font-size: 11px;
  }
</style>
