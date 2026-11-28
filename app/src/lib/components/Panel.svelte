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
  import RunSetupHome from "./RunSetupHome.svelte";
  import { loadRunSetup } from "$lib/runSetup";
  import { loadUiPreferences, saveUiPreference } from "$lib/uiPreferences";

  let setupReady = $state(false);
  let showRunHome = $state(false);

  onMount(() => {
    compactMode.set(loadUiPreferences().compactMode);
    const unsubscribeCompactMode = compactMode.subscribe((value) =>
      saveUiPreference("compactMode", value),
    );
    showRunHome = loadRunSetup() === null;
    setupReady = true;
    initAppListeners();
    return () => {
      unsubscribeCompactMode();
      teardownAppListeners();
    };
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
      aria-label={$compactMode ? "Expand dashboard" : "Collapse dashboard"}
      onclick={() => compactMode.set(!$compactMode)}
    >
      {$compactMode ? "▸▸" : "◂▸"}
    </button>
    <span class="brand">Shimmerogue</span>
    <button class="setup-btn" onclick={() => (showRunHome = !showRunHome)}>
      <span aria-hidden="true">＋</span>
      {showRunHome ? "Dashboard" : "How to start"}
    </button>
    <button
      class="icon-btn"
      title="Debug controls"
      aria-label="Toggle developer controls"
      aria-pressed={$devPanelOpen}
      onclick={() => devPanelOpen.set(!$devPanelOpen)}
    >
      ⚙
    </button>
  </div>

  <DevPanel open={$devPanelOpen} />

  {#if !setupReady}
    <div class="loading-state">Loading Shimmerogue…</div>
  {:else if showRunHome}
    <RunSetupHome
      initialMode={$runState?.mode ?? "classic"}
      connected={$runState?.connected ?? false}
      onContinue={() => (showRunHome = false)}
      onStarted={() => (showRunHome = false)}
    />
  {:else if showCompact}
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

  .icon-btn:focus-visible,
  .setup-btn:focus-visible,
  .vault-btn:focus-visible {
    outline: 2px solid var(--tier-stormborn);
    outline-offset: 2px;
  }

  .setup-btn {
    display: flex;
    align-items: center;
    gap: 5px;
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    padding: 4px 8px;
    background: var(--bg-2);
    color: var(--text-1);
    font-size: 11px;
    font-weight: 600;
    -webkit-app-region: no-drag;
  }

  .setup-btn:hover {
    border-color: var(--accent);
    color: var(--text-0);
  }

  .loading-state {
    display: grid;
    flex: 1;
    place-items: center;
    color: var(--text-2);
    font-size: 12px;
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
