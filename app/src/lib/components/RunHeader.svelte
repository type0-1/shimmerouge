<script lang="ts">
  import type { RunState } from "$lib/types";
  import { startRun } from "$lib/stores/appStore";
  import { loadRunSetup } from "$lib/runSetup";

  let { run }: { run: RunState | null } = $props();
  let starting = $state(false);
  let startError = $state("");

  function formatTimer(totalSeconds: number): string {
    const h = Math.floor(totalSeconds / 3600);
    const m = Math.floor((totalSeconds % 3600) / 60);
    const s = totalSeconds % 60;
    const pad = (n: number) => n.toString().padStart(2, "0");
    return h > 0 ? `${h}:${pad(m)}:${pad(s)}` : `${pad(m)}:${pad(s)}`;
  }

  const modeLabel: Record<string, string> = { classic: "Classic", chaos: "Chaos", custom: "Custom" };
  const connectionLabel = $derived(
    !run?.connected ? "Waiting for game" : run.started ? "Playing" : "Game ready",
  );

  async function beginRun() {
    if (!run?.connected || run.started || starting) return;
    starting = true;
    startError = "";
    const setup = loadRunSetup() ?? {
      mode: run.mode,
      customRules: { oneEncounterPerArea: true, permadeath: true, levelCap: true },
    };
    try {
      await startRun(setup);
    } catch (error) {
      startError = typeof error === "string" ? error : "Could not start the run.";
    } finally {
      starting = false;
    }
  }
</script>

{#if run}
  <header class="header" class:golden={run.isGoldenRun}>
    {#if run.isGoldenRun}<div class="golden-shimmer"></div>{/if}
    <div class="row-1">
      <span class="run-number">Run #{run.runNumber}</span>
      <span class="mode">{modeLabel[run.mode] ?? run.mode}</span>
      <span class="conn" class:live={run.connected} role="status" aria-live="polite">
        <span class="conn-dot"></span>
        {connectionLabel}
      </span>
      {#if !run.started}
        <button class="start-run" type="button" disabled={!run.connected || starting} onclick={beginRun}>
          {starting ? "Starting…" : "Start run"}
        </button>
      {/if}
      {#if run.isGoldenRun}<span class="golden-badge">✦ Golden Run</span>{/if}
    </div>
    <div class="row-2">
      <span class="stat">
        <span class="stat-label">Heat</span>
        <span class="stat-value">{run.heatLevel}</span>
      </span>
      <span class="stat timer">
        <span class="stat-label">Time</span>
        <span class="stat-value mono">{formatTimer(run.timerSeconds)}</span>
      </span>
      <span class="stat">
        <span class="stat-label">Currency</span>
        <span class="stat-value">◆ {run.currency.toLocaleString()}</span>
      </span>
    </div>
  </header>
  {#if startError}<p class="start-error" role="alert">{startError}</p>{/if}
{/if}

<style>
  .header {
    position: relative;
    padding: 10px 14px;
    background: var(--bg-1);
    border-bottom: 1px solid var(--border);
    overflow: hidden;
    transition: background 0.6s ease;
  }

  .header.golden {
    background: linear-gradient(135deg, #4a3a10, #7a5c14 40%, #4a3a10);
  }

  .golden-shimmer {
    position: absolute;
    inset: 0;
    background: linear-gradient(
      100deg,
      transparent 20%,
      rgba(255, 230, 160, 0.35) 45%,
      transparent 70%
    );
    background-size: 220% 100%;
    animation: shimmer-sweep 3.2s linear infinite;
    pointer-events: none;
  }

  @keyframes shimmer-sweep {
    from { background-position: 120% 0; }
    to { background-position: -40% 0; }
  }

  .row-1 {
    display: flex;
    align-items: center;
    gap: 8px;
    font-weight: 700;
    font-size: 14px;
    position: relative;
    z-index: 1;
  }

  .run-number {
    color: var(--text-0);
  }

  .mode {
    font-size: 10px;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--text-2);
    border: 1px solid var(--border);
    border-radius: 999px;
    padding: 1px 8px;
  }

  .start-run {
    border: 1px solid var(--tier-stormborn);
    border-radius: var(--radius-sm);
    padding: 3px 8px;
    background: var(--tier-stormborn);
    color: #07151b;
    font: inherit;
    font-size: 10px;
    font-weight: 700;
  }

  .start-run:disabled {
    cursor: not-allowed;
    opacity: 0.45;
  }

  .start-run:focus-visible {
    outline: 2px solid var(--text-0);
    outline-offset: 2px;
  }

  .start-error {
    margin: 0;
    padding: 4px 14px;
    background: var(--bg-1);
    color: var(--danger);
    font-size: 10px;
  }

  .conn {
    display: flex;
    align-items: center;
    gap: 4px;
    font-size: 9px;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--text-2);
  }

  .conn-dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: #ff5d7a;
  }

  .conn.live {
    color: #6fe08a;
  }

  .conn.live .conn-dot {
    background: #6fe08a;
    box-shadow: 0 0 4px #6fe08a;
  }

  .golden-badge {
    margin-left: auto;
    font-size: 10px;
    color: var(--gold);
    font-weight: 700;
    letter-spacing: 0.03em;
  }

  .row-2 {
    display: flex;
    gap: 16px;
    margin-top: 6px;
    position: relative;
    z-index: 1;
  }

  .stat {
    display: flex;
    flex-direction: column;
    gap: 1px;
  }

  .stat-label {
    font-size: 9px;
    text-transform: uppercase;
    letter-spacing: 0.05em;
    color: var(--text-2);
  }

  .header.golden .stat-label {
    color: #e8d9ab;
  }

  .stat-value {
    font-size: 13px;
    font-weight: 600;
  }

  .mono {
    font-family: "SF Mono", ui-monospace, monospace;
  }
</style>
