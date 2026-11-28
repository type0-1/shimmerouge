<script lang="ts">
  import { onMount } from "svelte";
  import "$lib/theme.css";
  import { getVault } from "$lib/stores/appStore";
  import type { VaultData } from "$lib/types";
  import VariantGrid from "$lib/components/vault/VariantGrid.svelte";
  import RunCardsGrid from "$lib/components/vault/RunCardsGrid.svelte";
  import UnlockTree from "$lib/components/vault/UnlockTree.svelte";
  import RecordsPanel from "$lib/components/vault/RecordsPanel.svelte";

  let { embedded = false }: { embedded?: boolean } = $props();

  let data = $state<VaultData | null>(null);
  let loading = $state(true);

  async function load() {
    loading = true;
    data = await getVault();
    loading = false;
  }

  onMount(load);
</script>

<div class="vault-window" class:embedded>
  <header>
    <h1>The Vault</h1>
    <button class="refresh" onclick={load}>⟳ Refresh</button>
  </header>

  {#if loading && !data}
    <p class="loading">Loading vault...</p>
  {:else if data}
    <div class="body">
      <div class="col">
        <VariantGrid {data} />
        <RunCardsGrid cards={data.runCards} />
      </div>
      <div class="col narrow">
        <RecordsPanel records={data.records} />
        <UnlockTree unlocks={data.unlocks} />
      </div>
    </div>
  {/if}
</div>

<style>
  .vault-window {
    min-height: 100vh;
    background: var(--bg-0);
    padding: 20px 28px 40px;
  }

  .vault-window.embedded {
    height: 100%;
    min-height: 0;
    overflow-y: auto;
    padding: 14px;
  }

  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    margin-bottom: 20px;
  }

  h1 {
    margin: 0;
    font-size: 20px;
    letter-spacing: 0.02em;
  }

  .refresh {
    background: var(--bg-2);
    border: 1px solid var(--border);
    color: var(--text-1);
    border-radius: var(--radius-sm);
    padding: 6px 14px;
    font-size: 12px;
  }

  .refresh:hover {
    border-color: var(--accent);
    color: var(--text-0);
  }

  .loading {
    color: var(--text-2);
  }

  .body {
    display: grid;
    grid-template-columns: 2fr 1fr;
    gap: 28px;
  }

  .vault-window.embedded .body {
    grid-template-columns: minmax(0, 1fr);
    gap: 0;
  }

  .vault-window.embedded .col.narrow {
    min-width: 0;
  }

  .col.narrow {
    min-width: 220px;
  }

  @media (max-width: 760px) {
    .body {
      grid-template-columns: 1fr;
    }
  }
</style>
