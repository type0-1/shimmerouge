<script lang="ts">
  import { onMount } from "svelte";
  import type { RunState } from "$lib/types";
  import {
    loadRunSetup,
    saveRunSetup,
    type CustomRunRules,
    type RunMode,
  } from "$lib/runSetup";
  import { startRun as createRun } from "$lib/stores/appStore";

  let {
    initialMode,
    connected,
    onContinue,
    onStarted,
  }: {
    initialMode: RunState["mode"];
    connected: boolean;
    onContinue: () => void;
    onStarted: () => void;
  } = $props();

  let mode = $state<RunMode>("classic");
  let customRules = $state<CustomRunRules>({
    oneEncounterPerArea: true,
    permadeath: true,
    levelCap: true,
  });
  let saved = $state(false);
  let message = $state("");
  let starting = $state(false);
  let homeElement: HTMLElement | null = null;

  const modes: { id: RunMode; name: string; tag: string; description: string }[] = [
    {
      id: "classic",
      name: "Classic",
      tag: "NUZLOCKE",
      description: "One catch per area, permadeath, and badge-based level caps.",
    },
    {
      id: "chaos",
      name: "Chaos",
      tag: "HIGH VARIANCE",
      description: "Classic stakes, with more curses and stronger rewards.",
    },
    {
      id: "custom",
      name: "Custom",
      tag: "YOUR RULES",
      description: "Choose which core Nuzlocke rules to use.",
    },
  ];

  onMount(() => {
    homeElement?.focus();
    const setup = loadRunSetup();
    mode = setup?.mode ?? initialMode;
    if (setup) {
      customRules = setup.customRules;
      saved = true;
    }
  });

  function saveSetup() {
    const ok = saveRunSetup({ mode, customRules });
    saved = ok;
    message = ok
      ? "Saved on this device. This only records the setup; it does not start a run."
      : "Could not save this setup in this window.";
  }

  async function beginRun() {
    if (!connected || starting) return;
    starting = true;
    message = "";
    const setup = { mode, customRules };
    try {
      await createRun(setup);
      saved = saveRunSetup(setup) || saved;
      onStarted();
    } catch (error) {
      message = typeof error === "string" ? error : "Could not start the run.";
    } finally {
      starting = false;
    }
  }
</script>

<main class="home" bind:this={homeElement} tabindex="-1" aria-labelledby="home-title">
  <header class="intro">
    <p class="eyebrow">FIRST RUN SETUP</p>
    <h1 id="home-title">Set up your run</h1>
    <p class="intro-copy">Choose your rules, then open White 2 in Shimmerogue.</p>
  </header>

  <section class="steps" aria-label="Getting started">
    <div class="step">
      <span class="step-index">01</span>
      <div class="step-content">
        <div class="step-title-row">
          <h2>Boot White 2 in Shimmerogue</h2>
          <span class="connection" class:live={connected} role="status" aria-live="polite" aria-atomic="true">
            <span class="connection-dot"></span>
            {connected ? "Connected" : "Waiting"}
          </span>
        </div>
        <p>Choose Play in the top bar, select your ROM and an optional copied save, then boot it. The run dashboard follows your game.</p>
      </div>
    </div>

    <div class="step step-mode">
      <span class="step-index">02</span>
      <div class="step-content">
        <h2>Choose a run type</h2>
        <fieldset class="mode-picker">
          <legend class="sr-only">Run type</legend>
          {#each modes as option (option.id)}
            <button
              class="mode-option"
              class:selected={mode === option.id}
              type="button"
              aria-pressed={mode === option.id}
              onclick={() => {
                mode = option.id;
                message = "";
              }}
            >
              <span class="mode-topline">
                <span class="mode-name">{option.name}</span>
                <span class="mode-tag">{option.tag}</span>
              </span>
              <span class="mode-description">{option.description}</span>
            </button>
          {/each}
        </fieldset>

        {#if mode === "custom"}
          <div class="custom-rules">
            <h3>Core rules</h3>
            <label class="rule-row">
              <span>
                <strong>One encounter per area</strong>
                <small>Only the first eligible wild encounter counts.</small>
              </span>
              <input type="checkbox" bind:checked={customRules.oneEncounterPerArea} />
            </label>
            <label class="rule-row">
              <span>
                <strong>Permadeath</strong>
                <small>Fainted Pokémon leave the active party.</small>
              </span>
              <input type="checkbox" bind:checked={customRules.permadeath} />
            </label>
            <label class="rule-row">
              <span>
                <strong>Badge level caps</strong>
                <small>Limit levels to the next Gym Leader’s ace.</small>
              </span>
              <input type="checkbox" bind:checked={customRules.levelCap} />
            </label>
          </div>
        {:else}
          <ul class="rule-summary">
            <li>One eligible encounter per area</li>
            <li>Faints are final unless a rare earned revive is spent</li>
            <li>Level cap follows the next Gym Leader’s ace</li>
            {#if mode === "chaos"}
              <li>More curses and higher rewards at milestones</li>
            {/if}
          </ul>
        {/if}
      </div>
    </div>

    <div class="step">
      <span class="step-index">03</span>
      <div class="step-content">
        <h2>Play in one workspace</h2>
        <p>The game and run dashboard share the same session. A connected RetroArch game is used when Shimmerogue is not running a game.</p>
      </div>
    </div>
  </section>

  <footer class="home-footer">
    <p id="run-setup-status" class="setup-note" aria-live="polite">
      {message || "Connect White 2 to start a run. Gameplay rule enforcement is still in development."}
    </p>
    <div class="actions">
      <button class="continue-btn" type="button" onclick={onContinue}>
        {saved ? "Open dashboard" : "Skip for now"}
      </button>
      <button class="save-setup-btn" type="button" onclick={saveSetup}>
        {saved ? "Save changes" : "Save setup"}
      </button>
      <button
        class="start-btn"
        type="button"
        disabled={!connected || starting}
        aria-describedby="run-setup-status"
        title={connected ? "Start a run for the connected White 2 save" : "Start White 2 in Shimmerogue or connect a game first"}
        onclick={beginRun}
      >
        {starting ? "Starting…" : "Start run"}
      </button>
    </div>
  </footer>
</main>

<style>
  .home {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    padding: 18px 16px 16px;
    background:
      linear-gradient(90deg, rgba(79, 210, 255, 0.045), transparent 38%),
      var(--bg-0);
  }

  .intro {
    padding: 3px 0 15px;
    border-bottom: 1px solid var(--border);
  }

  .eyebrow {
    margin: 0 0 6px;
    color: var(--tier-stormborn);
    font-size: 10px;
    font-weight: 700;
    letter-spacing: 0.12em;
  }

  h1,
  h2,
  h3,
  p {
    margin-top: 0;
  }

  h1 {
    margin-bottom: 6px;
    font-size: 22px;
    line-height: 1.15;
  }

  .intro-copy {
    max-width: 38ch;
    margin: 0;
    color: var(--text-1);
    font-size: 12px;
    line-height: 1.45;
  }

  .steps {
    display: grid;
  }

  .step {
    display: grid;
    grid-template-columns: 28px minmax(0, 1fr);
    gap: 10px;
    padding: 14px 0;
    border-bottom: 1px solid var(--border);
  }

  .step-index {
    padding-top: 1px;
    color: var(--tier-stormborn);
    font-family: "SF Mono", ui-monospace, monospace;
    font-size: 11px;
    font-weight: 700;
  }

  .step-content {
    min-width: 0;
  }

  .step-content h2 {
    margin: 0 0 8px;
    font-size: 13px;
  }

  .step-content > p {
    margin: 0;
    color: var(--text-1);
    font-size: 11px;
    line-height: 1.5;
  }

  .step-title-row {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 8px;
  }

  .step-title-row h2 {
    padding-top: 2px;
  }

  .connection {
    display: inline-flex;
    flex: 0 0 auto;
    align-items: center;
    gap: 5px;
    padding: 3px 7px;
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    color: var(--text-2);
    font-size: 9px;
    font-weight: 700;
    text-transform: uppercase;
  }

  .connection-dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--danger);
  }

  .connection.live {
    border-color: rgba(111, 224, 138, 0.35);
    color: #6fe08a;
  }

  .connection.live .connection-dot {
    background: #6fe08a;
  }

  .mode-picker {
    display: grid;
    gap: 7px;
    min-width: 0;
    margin: 0;
    padding: 0;
    border: 0;
  }

  .sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    padding: 0;
    margin: -1px;
    overflow: hidden;
    clip: rect(0, 0, 0, 0);
    white-space: nowrap;
    border: 0;
  }

  .mode-option {
    display: block;
    width: 100%;
    padding: 9px 10px;
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    background: var(--bg-2);
    color: var(--text-0);
    text-align: left;
  }

  .mode-option:hover {
    border-color: var(--text-2);
  }

  .mode-option.selected {
    border-color: var(--tier-stormborn);
    background: color-mix(in srgb, var(--tier-stormborn) 8%, var(--bg-2));
    box-shadow: inset 3px 0 var(--tier-stormborn);
  }

  button:focus-visible,
  input:focus-visible {
    outline: 2px solid var(--tier-stormborn);
    outline-offset: 2px;
  }

  .mode-topline {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 8px;
    margin-bottom: 3px;
  }

  .mode-name {
    font-size: 12px;
    font-weight: 700;
  }

  .mode-tag {
    color: var(--text-2);
    font-size: 9px;
    font-weight: 700;
    letter-spacing: 0.06em;
  }

  .mode-description,
  .rule-row small {
    display: block;
    color: var(--text-1);
    font-size: 10px;
    line-height: 1.4;
  }

  .rule-summary {
    display: grid;
    gap: 5px;
    margin: 9px 0 0;
    padding-left: 16px;
    color: var(--text-1);
    font-size: 10px;
    line-height: 1.4;
  }

  .rule-summary li::marker {
    color: var(--tier-stormborn);
  }

  .custom-rules {
    margin-top: 9px;
  }

  .custom-rules h3 {
    margin-bottom: 3px;
    color: var(--text-2);
    font-size: 10px;
    font-weight: 700;
    text-transform: uppercase;
  }

  .rule-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 8px 0;
    border-top: 1px solid var(--border);
  }

  .rule-row strong {
    display: block;
    margin-bottom: 2px;
    font-size: 11px;
  }

  .rule-row input {
    width: 18px;
    height: 18px;
    flex: 0 0 18px;
    accent-color: var(--tier-stormborn);
  }

  .home-footer {
    padding-top: 12px;
  }

  .setup-note {
    margin: 0 0 10px;
    color: var(--text-2);
    font-size: 10px;
    line-height: 1.45;
  }

  .actions {
    display: flex;
    justify-content: space-between;
    gap: 8px;
  }

  .continue-btn,
  .save-setup-btn,
  .start-btn {
    min-height: 36px;
    padding: 0 12px;
    border-radius: var(--radius-sm);
    font-size: 11px;
    font-weight: 600;
  }

  .continue-btn {
    border: 1px solid var(--border);
    background: var(--bg-2);
    color: var(--text-1);
  }

  .save-setup-btn {
    border: 1px solid var(--border);
    background: var(--bg-2);
    color: var(--text-1);
  }

  .start-btn {
    border: 1px solid var(--tier-stormborn);
    background: var(--tier-stormborn);
    color: #07151b;
  }

  .continue-btn:hover,
  .save-setup-btn:hover,
  .start-btn:hover:not(:disabled) {
    filter: brightness(1.08);
  }

  .start-btn:disabled {
    cursor: not-allowed;
    opacity: 0.45;
  }

  @media (max-width: 340px) {
    .actions {
      display: grid;
      grid-template-columns: 1fr 1fr;
    }

    .start-btn {
      grid-column: 1 / -1;
    }
  }
</style>