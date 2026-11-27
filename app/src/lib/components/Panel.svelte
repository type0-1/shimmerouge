<script lang="ts">
  import { onMount } from "svelte";
  import {
    runState,
    team,
    rules,
    area,
    logEntries,
    variantReveal,
    draftChoice,
    ruleWarning,
    runSummary,
    compactMode,
    devPanelOpen,
    initAppListeners,
    teardownAppListeners,
    openVaultWindow,
    dismissRunSummary,
  } from "$lib/stores/appStore";
  // The embedded-melonDS window. Deliberately imported from $lib/emu rather
  // than appStore: that store is the RetroArch-backed live panel and the two
  // paths share no state.
  import { openEmulatorWindow } from "$lib/emu";
  import RunHeader from "./RunHeader.svelte";
  import TeamPanel from "./TeamPanel.svelte";
  import RulesPanel from "./RulesPanel.svelte";
  import AreaPanel from "./AreaPanel.svelte";
  import RunLog from "./RunLog.svelte";
  import CompactStrip from "./CompactStrip.svelte";
  import DevPanel from "./DevPanel.svelte";
  import VariantRevealOverlay from "./VariantRevealOverlay.svelte";
  import DraftOverlay from "./DraftOverlay.svelte";
  import WarningOverlay from "./WarningOverlay.svelte";
  import RunOverOverlay from "./RunOverOverlay.svelte";

  onMount(() => {
    initAppListeners();
    return () => teardownAppListeners();
  });

  const anyOverlayActive = $derived(
    !!$variantReveal || !!$draftChoice || !!$ruleWarning || !!$runSummary,
  );
  const showCompact = $derived($compactMode && !anyOverlayActive);
</script>

<div class="panel-root">
  <div class="topbar">
    <button
      class="icon-btn"
      title={$compactMode ? "Expand panel" : "Collapse to compact strip"}
      onclick={() => compactMode.set(!$compactMode)}
    >
      {$compactMode ? "▸▸" : "◂▸"}
    </button>
    <span class="brand">Shimmerogue</span>
    <button class="icon-btn" title="Debug controls" onclick={() => devPanelOpen.set(!$devPanelOpen)}>
      ⚙
    </button>
  </div>

  <DevPanel open={$devPanelOpen} />

  {#if showCompact}
    <CompactStrip team={$team} area={$area} onExpand={() => compactMode.set(false)} />
  {:else}
    <RunHeader run={$runState} />
    <div class="scroll-body">
      <TeamPanel team={$team} />
      <RulesPanel rules={$rules} />
      <AreaPanel area={$area} />
      <RunLog entries={$logEntries} />
    </div>
    <div class="footer">
      <button class="vault-btn" onclick={() => openVaultWindow()}>🗄 Vault</button>
      <button
        class="vault-btn"
        onclick={() => openEmulatorWindow()}
        title="Play White 2 in an embedded melonDS core. Separate from the RetroArch connection this panel reads from."
      >
        🎮 Emulator
      </button>
    </div>
  {/if}

  {#if $variantReveal}
    <VariantRevealOverlay reveal={$variantReveal} onDismiss={() => variantReveal.set(null)} />
  {/if}
  {#if $draftChoice}
    <DraftOverlay choice={$draftChoice} onResolved={() => draftChoice.set(null)} />
  {/if}
  {#if $ruleWarning}
    <WarningOverlay warning={$ruleWarning} onAcknowledged={() => ruleWarning.set(null)} />
  {/if}
  {#if $runSummary}
    <RunOverOverlay summary={$runSummary} onDismiss={dismissRunSummary} />
  {/if}
</div>

<style>
  .panel-root {
    position: relative;
    height: 100vh;
    display: flex;
    flex-direction: column;
    background: var(--bg-0);
  }

  .topbar {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 10px;
    background: var(--bg-1);
    border-bottom: 1px solid var(--border);
    -webkit-app-region: drag;
  }

  .brand {
    flex: 1;
    font-size: 11px;
    font-weight: 700;
    letter-spacing: 0.04em;
    color: var(--text-2);
    text-align: center;
  }

  .icon-btn {
    background: none;
    border: none;
    color: var(--text-2);
    font-size: 12px;
    padding: 2px 6px;
    border-radius: var(--radius-sm);
    -webkit-app-region: no-drag;
  }

  .icon-btn:hover {
    color: var(--text-0);
    background: var(--bg-3);
  }

  .scroll-body {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
  }

  .footer {
    padding: 10px 14px;
    border-top: 1px solid var(--border);
    display: flex;
    gap: 6px;
  }

  .vault-btn {
    width: 100%;
    background: var(--bg-2);
    border: 1px solid var(--border);
    color: var(--text-0);
    border-radius: var(--radius-md);
    padding: 9px;
    font-size: 12px;
    font-weight: 600;
    letter-spacing: 0.02em;
  }

  .vault-btn:hover {
    border-color: var(--accent);
    background: var(--bg-3);
  }
</style>
