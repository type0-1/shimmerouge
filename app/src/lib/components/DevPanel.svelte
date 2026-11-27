<script lang="ts">
  import { slide } from "svelte/transition";
  import {
    debugTriggerVariantReveal,
    debugTriggerDraft,
    debugTriggerWarning,
    debugTriggerRunOver,
    debugDamageRandomSlot,
    debugAddLogEntry,
    debugAdvanceArea,
    debugToggleGoldenRun,
  } from "$lib/stores/appStore";

  let { open }: { open: boolean } = $props();

  const actions: { label: string; fn: () => Promise<unknown> }[] = [
    { label: "Variant reveal", fn: debugTriggerVariantReveal },
    { label: "Open draft", fn: debugTriggerDraft },
    { label: "Rule warning", fn: debugTriggerWarning },
    { label: "Run over", fn: debugTriggerRunOver },
    { label: "Damage random slot", fn: debugDamageRandomSlot },
    { label: "Add log entry", fn: debugAddLogEntry },
    { label: "Advance area", fn: debugAdvanceArea },
    { label: "Toggle golden run", fn: debugToggleGoldenRun },
  ];
</script>

{#if open}
  <div class="dev-panel" transition:slide={{ duration: 160 }}>
    <div class="label">Debug: trigger mock events</div>
    <div class="buttons">
      {#each actions as a (a.label)}
        <button onclick={() => a.fn()}>{a.label}</button>
      {/each}
    </div>
  </div>
{/if}

<style>
  .dev-panel {
    background: #050507;
    border-bottom: 1px solid var(--border);
    padding: 8px 10px;
  }

  .label {
    font-size: 9px;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--text-2);
    margin-bottom: 6px;
  }

  .buttons {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
  }

  button {
    background: var(--bg-3);
    border: 1px solid var(--border);
    color: var(--text-1);
    border-radius: var(--radius-sm);
    padding: 4px 8px;
    font-size: 10px;
  }

  button:hover {
    border-color: var(--accent);
    color: var(--text-0);
  }
</style>
