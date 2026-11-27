<script lang="ts">
  import type { VaultData } from "$lib/types";

  let { records }: { records: VaultData["records"] } = $props();
</script>

<section class="records">
  <h2>Records</h2>
  <div class="list">
    <div class="record">
      <span class="label">Rarest find</span>
      <span class="value">{records.rarestFind}</span>
    </div>
    <div class="record">
      <span class="label">Luckiest run</span>
      <span class="value">{records.luckiestRun}</span>
    </div>
    <div class="record">
      <span class="label">Longest dry streak</span>
      <span class="value">{records.longestDryStreak}</span>
    </div>
  </div>
</section>

<style>
  h2 {
    font-size: 13px;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--text-2);
    margin: 0 0 10px;
  }

  .list {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .record {
    display: flex;
    flex-direction: column;
    background: var(--bg-2);
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    padding: 8px 10px;
  }

  .label {
    font-size: 10px;
    color: var(--text-2);
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }

  .value {
    font-size: 13px;
    margin-top: 2px;
  }
</style>
