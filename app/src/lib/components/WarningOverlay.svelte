<script lang="ts">
  import { fade, scale } from "svelte/transition";
  import type { RuleWarning } from "$lib/types";
  import { acknowledgeWarning } from "$lib/stores/appStore";

  let { warning, onAcknowledged }: { warning: RuleWarning; onAcknowledged: () => void } = $props();

  let acking = $state(false);

  async function ack() {
    if (acking) return;
    acking = true;
    try {
      await acknowledgeWarning();
    } finally {
      onAcknowledged();
    }
  }
</script>

<div class="overlay" class:freeze={warning.severity === "freeze"} transition:fade={{ duration: 150 }}>
  <div class="frost"></div>
  <div
    class="box"
    role="alertdialog"
    aria-modal="true"
    aria-labelledby="warning-title"
    aria-describedby="warning-message"
    tabindex="-1"
    transition:scale={{ duration: 200, start: 0.9 }}
  >
    <div class="icon" aria-hidden="true">{warning.severity === "freeze" ? "🧊" : "⚠️"}</div>
    <h2 class="label" id="warning-title">{warning.severity === "freeze" ? "Game Frozen" : "Rule Notice"}</h2>
    <p class="message" id="warning-message">{warning.message}</p>
    <button class="ack" onclick={ack} disabled={acking}>Acknowledge</button>
  </div>
</div>

<style>
  .overlay {
    position: absolute;
    inset: 0;
    z-index: 45;
    display: flex;
    align-items: center;
    justify-content: center;
    background: rgba(10, 14, 20, 0.55);
  }

  .overlay.freeze {
    background: rgba(10, 18, 28, 0.78);
  }

  .frost {
    position: absolute;
    inset: 0;
    backdrop-filter: blur(2px);
    pointer-events: none;
  }

  .box {
    position: relative;
    z-index: 1;
    background: var(--bg-2);
    border: 1px solid var(--danger);
    box-shadow: 0 0 24px -4px var(--danger);
    border-radius: var(--radius-lg);
    padding: 22px 26px;
    width: 260px;
    text-align: center;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
  }

  .icon {
    font-size: 26px;
  }

  .label {
    font-weight: 700;
    letter-spacing: 0.03em;
    text-transform: uppercase;
    font-size: 11px;
    color: var(--danger);
  }

  .message {
    margin: 4px 0 2px;
    font-size: 13px;
    color: var(--text-0);
    line-height: 1.5;
  }

  .ack {
    margin-top: 10px;
    background: var(--danger);
    color: #1a0509;
    border: none;
    border-radius: var(--radius-sm);
    padding: 8px 20px;
    font-weight: 700;
    font-size: 12px;
  }

  .ack:hover {
    filter: brightness(1.1);
  }

  .ack:disabled {
    opacity: 0.6;
    cursor: default;
  }
</style>
