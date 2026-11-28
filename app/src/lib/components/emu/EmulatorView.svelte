<script lang="ts">
  // Embedded melonDS view. It can render as the main Play workspace pane or
  // in the optional standalone Emulator window.
  import { onMount, onDestroy } from "svelte";
  import { listen, type UnlistenFn } from "@tauri-apps/api/event";
  import type { RuleWarning } from "$lib/types";
  import {
    emuStart,
    emuStop,
    emuStatus,
    emuDefaultRomPath,
    emuFrame,
    emuKey,
    emuClearKeys,
    emuTouch,
    emuReleaseTouch,
    emuSetPaused,
    emuSetSpeed,
    emuStep,
    emuFlushSave,
    emuProbe,
    emuFloodPalette,
    emptyStatus,
    KEY_LEGEND,
    BOUND_CODES,
    type EmuStatus,
    type GpuProbe,
  } from "$lib/emu";
  import { loadUiPreferences, saveUiPreference } from "$lib/uiPreferences";
  import WarningOverlay from "../WarningOverlay.svelte";

  let { workspace = false }: { workspace?: boolean } = $props();

  const SCREEN_W = 256;
  const SCREEN_H = 192;

  let canvas = $state<HTMLCanvasElement | null>(null);
  let ctx: CanvasRenderingContext2D | null = null;

  let status = $state<EmuStatus>(emptyStatus);
  let romPath = $state("");
  let savePath = $state("");
  let starting = $state(false);
  let message = $state<string | null>(null);
  let activeWarning = $state<RuleWarning | null>(null);
  let probe = $state<GpuProbe | null>(null);
  let probing = $state(false);
  let flooding = $state(false);
  let diagnosticsOpen = $state(false);
  let scale = $state<1 | 2>(2);
  let preferencesLoaded = $state(false);

  $effect(() => {
    if (preferencesLoaded) saveUiPreference("emulatorScale", scale);
  });

  // Frame-loop bookkeeping. `lastSeq` is what the canvas currently shows; the
  // backend skips sending pixels we already have.
  let lastSeq = 0;
  let drawn = $state(0);
  let drawnFps = $state(0);
  let rafHandle = 0;
  let statusTimer: ReturnType<typeof setInterval> | undefined;
  let fpsWindowStart = 0;
  let fpsWindowFrames = 0;
  let stopped = false;
  let warningUnlisteners: UnlistenFn[] = [];

  onMount(async () => {
    warningUnlisteners = await Promise.all([
      listen<RuleWarning>("warning:show", (event) => (activeWarning = event.payload)),
      listen<Record<string, never>>("warning:cleared", () => (activeWarning = null)),
    ]);
    scale = loadUiPreferences().emulatorScale;
    preferencesLoaded = true;
    if (canvas) {
      ctx = canvas.getContext("2d", { alpha: false });
      // Nearest-neighbour: the DS is 256x192 and smoothing a 2x upscale of
      // pixel art looks like a blurred mistake.
      if (ctx) ctx.imageSmoothingEnabled = false;
    }
    romPath = (await emuDefaultRomPath()) ?? "";
    status = await emuStatus();
    fpsWindowStart = performance.now();
    rafHandle = requestAnimationFrame(pump);
    statusTimer = setInterval(refreshStatus, 500);
  });

  onDestroy(() => {
    stopped = true;
    cancelAnimationFrame(rafHandle);
    if (statusTimer) clearInterval(statusTimer);
    warningUnlisteners.forEach((unlisten) => unlisten());
    void stopFlood();
  });

  $effect(() => {
    if (!diagnosticsOpen && flooding) void stopFlood();
  });

  async function refreshStatus() {
    try {
      status = await emuStatus();
    } catch {
      // A failed status poll is not worth surfacing; the next one will tell.
    }
  }

  /** One presentation tick: ask for a frame, draw it if it's new. */
  async function pump() {
    if (stopped) return;
    try {
      const frame = await emuFrame(lastSeq);
      if (frame.pixels && ctx && canvas) {
        if (canvas.width !== frame.width || canvas.height !== frame.height) {
          canvas.width = frame.width;
          canvas.height = frame.height;
          ctx.imageSmoothingEnabled = false;
        }
        // Constructed over the IPC buffer directly, so the only copy is the
        // one putImageData has to make anyway.
        ctx.putImageData(new ImageData(frame.pixels, frame.width, frame.height), 0, 0);
        lastSeq = frame.seq;
        drawn += 1;
        fpsWindowFrames += 1;
      }
      const now = performance.now();
      if (now - fpsWindowStart > 500) {
        drawnFps = Math.round((fpsWindowFrames * 1000) / (now - fpsWindowStart));
        fpsWindowStart = now;
        fpsWindowFrames = 0;
      }
    } catch (e) {
      message = `frame: ${e}`;
    }
    // Chained rather than on a timer: requestAnimationFrame already paces to
    // the display, and awaiting before rescheduling means a slow IPC round
    // trip can never queue up behind itself.
    rafHandle = requestAnimationFrame(pump);
  }

  // ---- lifecycle ---------------------------------------------------------

  async function start() {
    starting = true;
    message = null;
    try {
      status = await emuStart(romPath.trim() || undefined, savePath.trim() || undefined);
      lastSeq = 0;
      flooding = false;
    } catch (e) {
      message = `${e}`;
    } finally {
      starting = false;
    }
  }

  async function stop() {
    try {
      status = await emuStop();
      lastSeq = 0;
      probe = null;
      flooding = false;
    } catch (e) {
      message = `${e}`;
    }
  }

  async function togglePause() {
    try {
      await emuSetPaused(!status.paused);
      await refreshStatus();
    } catch (e) {
      message = `${e}`;
    }
  }

  async function setSpeed(speed: number) {
    try {
      await emuSetSpeed(speed);
      await refreshStatus();
    } catch (e) {
      message = `${e}`;
    }
  }

  async function step(frames: number) {
    try {
      const ran = await emuStep(frames);
      message = `stepped ${ran} frame${ran === 1 ? "" : "s"}`;
    } catch (e) {
      message = `${e}`;
    }
  }

  async function toggleFlood() {
    const enabled = !flooding;
    flooding = enabled;
    try {
      await emuFloodPalette(enabled);
    } catch (e) {
      flooding = !enabled;
      message = `${e}`;
    }
  }

  async function stopFlood() {
    if (!flooding) return;
    flooding = false;
    try {
      await emuFloodPalette(false);
    } catch (e) {
      message = `${e}`;
    }
  }

  async function runProbe() {
    probing = true;
    try {
      probe = await emuProbe(120);
    } catch (e) {
      message = `${e}`;
    } finally {
      probing = false;
    }
  }

  async function flushSave() {
    try {
      await emuFlushSave();
      message = "save flushed";
    } catch (e) {
      message = `${e}`;
    }
  }

  // ---- keyboard ----------------------------------------------------------

  function isInteractiveTarget(target: EventTarget | null) {
    return (
      target instanceof HTMLInputElement ||
      target instanceof HTMLTextAreaElement ||
      target instanceof HTMLSelectElement ||
      target instanceof HTMLButtonElement ||
      (target instanceof HTMLElement && target.isContentEditable)
    );
  }

  function onKeyDown(event: KeyboardEvent) {
    if (isInteractiveTarget(event.target)) return;
    if (!BOUND_CODES.has(event.code)) return;
    event.preventDefault();
    // Auto-repeat would fire this at the OS repeat rate for a key that is
    // already held. The backend dedupes too, but not sending is cheaper.
    if (event.repeat) return;
    void emuKey(event.code, true);
  }

  function onKeyUp(event: KeyboardEvent) {
    if (isInteractiveTarget(event.target)) return;
    if (!BOUND_CODES.has(event.code)) return;
    event.preventDefault();
    void emuKey(event.code, false);
  }

  // A webview that loses focus mid-press never delivers the keyup, and the
  // DS would keep walking into a wall. Release everything instead.
  function onBlur() {
    void emuClearKeys();
  }

  // ---- touch screen ------------------------------------------------------

  let touching = false;

  /** Maps a pointer position to bottom-screen coordinates, or null if it is
   *  on the top screen (which the DS has no touch digitiser for). */
  function bottomScreenCoords(event: PointerEvent): { x: number; y: number } | null {
    if (!canvas) return null;
    const rect = canvas.getBoundingClientRect();
    const px = ((event.clientX - rect.left) / rect.width) * SCREEN_W;
    const py = ((event.clientY - rect.top) / rect.height) * (SCREEN_H * 2);
    if (py < SCREEN_H) return null;
    return {
      x: Math.max(0, Math.min(SCREEN_W - 1, Math.round(px))),
      y: Math.max(0, Math.min(SCREEN_H - 1, Math.round(py - SCREEN_H))),
    };
  }

  function onPointerDown(event: PointerEvent) {
    const p = bottomScreenCoords(event);
    if (!p) return;
    touching = true;
    canvas?.setPointerCapture(event.pointerId);
    void emuTouch(p.x, p.y);
  }

  function onPointerMove(event: PointerEvent) {
    if (!touching) return;
    const p = bottomScreenCoords(event);
    // Dragging off the bottom screen counts as lifting the stylus, which is
    // what the hardware does when you leave the digitiser.
    if (!p) {
      touching = false;
      void emuReleaseTouch();
      return;
    }
    void emuTouch(p.x, p.y);
  }

  function onPointerUp() {
    if (!touching) return;
    touching = false;
    void emuReleaseTouch();
  }

  // ---- on-screen pad ----------------------------------------------------

  function padDown(token: string, event: PointerEvent) {
    (event.currentTarget as HTMLElement)?.setPointerCapture?.(event.pointerId);
    void emuKey(token, true);
  }

  function padUp(token: string) {
    void emuKey(token, false);
  }

  function padButtonName(token: string) {
    if (["up", "down", "left", "right"].includes(token)) return `D-pad ${token}`;
    if (token === "start" || token === "select") return token === "start" ? "Start" : "Select";
    return `${token.toUpperCase()} button`;
  }

  function padKeyDown(token: string, event: KeyboardEvent) {
    if (event.key !== "Enter" && event.key !== " ") return;
    event.preventDefault();
    if (event.repeat) return;
    void emuKey(token, true);
  }

  function padKeyUp(token: string, event: KeyboardEvent) {
    if (event.key !== "Enter" && event.key !== " ") return;
    event.preventDefault();
    void emuKey(token, false);
  }

  // ---- derived readouts -------------------------------------------------

  const churnPerFrame = $derived(
    probe && probe.sampleFrames > 0
      ? (probe.paletteChurnBytes / probe.sampleFrames).toFixed(1)
      : "-",
  );
  const objChurnPerFrame = $derived(
    probe && probe.sampleFrames > 0
      ? (probe.objAChurnBytes / probe.sampleFrames).toFixed(1)
      : "-",
  );
  const hex = (n: number) => `0x${(n >>> 0).toString(16).toUpperCase().padStart(8, "0")}`;
</script>

<svelte:window onkeydown={onKeyDown} onkeyup={onKeyUp} onblur={onBlur} />

<div class="emu-root" class:workspace>
  <div class="topbar">
    <span class="title">Shimmerogue Player</span>
    <span
      class="tag"
      class:live={status.romLoaded && !status.paused}
      role="status"
      aria-live="polite"
      aria-atomic="true"
    >
      {status.romLoaded ? (status.paused ? "paused" : "running") : "idle"}
    </span>
    <span class="spacer"></span>
    {#if status.romLoaded}
      <span class="stat" title="Emulated frames per second, measured on the emulator thread"
        >{status.fps.toFixed(1)} fps</span
      >
      <span class="stat" title="Frames the canvas actually drew per second">{drawnFps} drawn</span>
      <span class="stat" title="Emulated frame counter">#{status.frameCount}</span>
    {/if}
  </div>

  {#if !status.romLoaded}
    <div class="loader">
      <label>
        <span>ROM path</span>
        <input
          type="text"
          bind:value={romPath}
          placeholder="/path/to/White 2.nds  (or set $SHIMMEROGUE_ROM)"
          spellcheck="false"
        />
      </label>
      <label>
        <span>Save file (optional)</span>
        <input
          type="text"
          bind:value={savePath}
          placeholder="leave empty to keep saves in memory only"
          spellcheck="false"
        />
      </label>
      <p class="hint">
        Leaving the save field empty keeps SRAM in memory, so nothing is written next to your
        cartridge dump and an existing playthrough can't be touched. Point it at a <em>copy</em> of
        a save when you want persistence.
      </p>
      <button class="primary" onclick={start} disabled={starting}>
        {starting ? "Booting…" : "Boot ROM"}
      </button>
    </div>
  {/if}

  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <div class="screen-wrap">
    <canvas
      bind:this={canvas}
      tabindex="0"
      aria-label="Nintendo DS dual-screen game view. Focus here to use keyboard controls."
      aria-describedby="emu-key-legend"
      width={SCREEN_W}
      height={SCREEN_H * 2}
      style:width={workspace ? "100%" : `${SCREEN_W * scale}px`}
      style:height={workspace ? "100%" : `${SCREEN_H * 2 * scale}px`}
      onpointerdown={onPointerDown}
      onpointermove={onPointerMove}
      onpointerup={onPointerUp}
      onpointercancel={onPointerUp}
      onblur={onBlur}
    ></canvas>
    <div class="screen-split"></div>
  </div>

  {#if status.romLoaded}
    <div class="controls">
      <button onclick={togglePause}>{status.paused ? "▶ Resume" : "⏸ Pause"}</button>
      <button onclick={() => step(1)}>Step 1</button>
      <button onclick={() => step(60)}>Step 60</button>
      <div class="speeds">
        {#each [0.5, 1, 2, 4] as s (s)}
          <button class:active={status.speed === s} onclick={() => setSpeed(s)}>{s}x</button>
        {/each}
        <button
          class:active={status.speed === 0}
          onclick={() => setSpeed(0)}
          title="Unlimited: the core runs as fast as it can (~14x realtime here). How you reach a battle without playing in real time."
        >
          max
        </button>
      </div>
      <span class="spacer"></span>
      <button onclick={() => (scale = scale === 2 ? 1 : 2)}>{scale}x view</button>
      <button onclick={flushSave}>Flush save</button>
      <button onclick={stop}>Stop</button>
    </div>

    <div class="pad">
      <div class="dpad">
        {#each [["up", "↑"], ["left", "←"], ["down", "↓"], ["right", "→"]] as [token, glyph] (token)}
          <button
            class={`d ${token}`}
            aria-label={padButtonName(token)}
            onpointerdown={(e) => padDown(token, e)}
            onpointerup={() => padUp(token)}
            onpointerleave={() => padUp(token)}
            onpointercancel={() => padUp(token)}
            onkeydown={(event) => padKeyDown(token, event)}
            onkeyup={(event) => padKeyUp(token, event)}
            onblur={() => padUp(token)}>{glyph}</button
          >
        {/each}
      </div>
      <div class="faces">
        {#each ["y", "x", "b", "a", "l", "r", "select", "start"] as token (token)}
          <button
            class="f"
            aria-label={padButtonName(token)}
            onpointerdown={(e) => padDown(token, e)}
            onpointerup={() => padUp(token)}
            onpointerleave={() => padUp(token)}
            onpointercancel={() => padUp(token)}
            onkeydown={(event) => padKeyDown(token, event)}
            onkeyup={(event) => padKeyUp(token, event)}
            onblur={() => padUp(token)}>{token.toUpperCase()}</button
          >
        {/each}
      </div>
    </div>

    <div class="legend" id="emu-key-legend">
      {#each KEY_LEGEND as entry (entry.keys)}
        <span><kbd>{entry.keys}</kbd>{entry.button}</span>
      {/each}
    </div>

    <details class="gpu" bind:open={diagnosticsOpen}>
      <summary>Developer diagnostics</summary>
      <div class="gpu-actions">
        <button class:active={flooding} onclick={toggleFlood} title="Writes magenta over all 2KB of GPU::Palette before every frame. If the screen turns magenta while the game keeps running, the emulator thread, the palette write path and the video transport are all working at once.">
          {flooding ? "Stop flooding palette" : "Flood palette (magenta)"}
        </button>
        <button onclick={runProbe} disabled={probing}>
          {probing ? "Sampling…" : "Probe GPU (120 frames)"}
        </button>
      </div>
      {#if probe}
        <table>
          <tbody>
            <tr>
              <th>DISPCNT A / B</th>
              <td>{hex(probe.dispcntA)} / {hex(probe.dispcntB)}</td>
            </tr>
            <tr>
              <th>OBJ ext-pal (bit 31)</th>
              <td class:warn={probe.objExtpalA || probe.objExtpalB}>
                A {probe.objExtpalA ? "ON" : "off"} / B {probe.objExtpalB ? "ON" : "off"}
                {#if probe.objExtpalA || probe.objExtpalB}
                  <em>- recolor target moves into VRAM</em>
                {/if}
              </td>
            </tr>
            <tr>
              <th>OBJ enabled (bit 12)</th>
              <td>A {probe.objEnabledA ? "yes" : "no"} / B {probe.objEnabledB ? "yes" : "no"}</td>
            </tr>
            <tr>
              <th>Palette churn</th>
              <td>
                {churnPerFrame} B/frame of 2048 · peak {probe.peakFrameChurnBytes} B in one frame
              </td>
            </tr>
            <tr>
              <th>OBJ-A churn</th>
              <td>{objChurnPerFrame} B/frame of 512</td>
            </tr>
            <tr>
              <th>Active sprites</th>
              <td>A {probe.activeSpritesA} / B {probe.activeSpritesB}</td>
            </tr>
            <tr>
              <th>64x64 4bpp banks (A)</th>
              <td>
                {probe.large4bppBanksA.length ? probe.large4bppBanksA.join(", ") : "none on screen"}
              </td>
            </tr>
          </tbody>
        </table>
      {/if}
    </details>
  {/if}

  {#if status.lastError || message}
    <div class="errors" role="status" aria-live="polite">
      {#if status.lastError}<div class="err">core: {status.lastError}</div>{/if}
      {#if message}<div class="note">{message}</div>{/if}
    </div>
  {/if}
  {#if activeWarning}
    <WarningOverlay warning={activeWarning} onAcknowledged={() => (activeWarning = null)} />
  {/if}
</div>

<style>
  .emu-root {
    position: relative;
    height: 100vh;
    display: flex;
    flex-direction: column;
    background: var(--bg-0);
    overflow-y: auto;
  }

  .emu-root.workspace {
    height: 100%;
    min-width: 0;
    min-height: 0;
    flex: 1;
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(230px, 32%);
    grid-template-rows: auto auto minmax(0, 1fr) auto auto auto auto;
    grid-template-areas:
      "topbar topbar"
      "loader loader"
      "screen controls"
      "screen pad"
      "screen legend"
      "screen gpu"
      "screen errors";
    overflow: auto;
  }

  .topbar {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px 10px;
    border-bottom: 1px solid var(--border);
    background: var(--bg-1);
    position: sticky;
    top: 0;
    z-index: 2;
  }

  .emu-root.workspace > .topbar {
    grid-area: topbar;
  }

  .title {
    font-size: 12px;
    font-weight: 600;
  }

  .tag {
    font-size: 9px;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--text-2);
    border: 1px solid var(--border);
    border-radius: 999px;
    padding: 2px 7px;
  }

  .tag.live {
    color: var(--tier-stormborn);
    border-color: var(--tier-stormborn);
  }

  .spacer {
    flex: 1;
  }

  .stat {
    font-size: 10px;
    color: var(--text-2);
    font-variant-numeric: tabular-nums;
  }

  .loader {
    padding: 12px 10px;
    display: flex;
    flex-direction: column;
    gap: 8px;
    border-bottom: 1px solid var(--border);
  }

  .emu-root.workspace > .loader {
    grid-area: loader;
  }

  .loader label {
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .loader label span {
    font-size: 9px;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--text-2);
  }

  .loader input {
    background: var(--bg-2);
    border: 1px solid var(--border);
    color: var(--text-0);
    border-radius: var(--radius-sm);
    padding: 6px 8px;
    font-size: 11px;
    font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
  }

  .loader input:focus {
    outline: none;
    border-color: var(--accent);
  }

  .hint {
    margin: 0;
    font-size: 10px;
    line-height: 1.45;
    color: var(--text-2);
  }

  .primary {
    background: var(--accent);
    border: none;
    color: white;
    border-radius: var(--radius-md);
    padding: 8px;
    font-size: 12px;
    font-weight: 600;
  }

  .primary:disabled {
    opacity: 0.5;
  }

  .screen-wrap {
    position: relative;
    align-self: center;
    margin: 10px 0;
    line-height: 0;
  }

  .emu-root.workspace .screen-wrap {
    grid-area: screen;
    width: 100%;
    height: auto;
    aspect-ratio: 2 / 3;
    max-width: min(100%, 42vh, 768px);
    align-self: center;
    justify-self: center;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
  }

  canvas {
    display: block;
    background: #000;
    border: 1px solid var(--border);
    border-radius: 4px;
    /* The DS is 256x192; a smoothed upscale of pixel art reads as a bug. */
    image-rendering: pixelated;
    touch-action: none;
  }

  .emu-root.workspace canvas {
    width: 100% !important;
    height: 100% !important;
    max-width: 100%;
  }

  /* Hairline marking the hinge, so the stacked screens don't read as one
     tall image. */
  .screen-split {
    position: absolute;
    left: 0;
    right: 0;
    height: 1px;
    background: var(--bg-0);
    pointer-events: none;
    top: 50%;
  }

  .controls,
  .gpu-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 5px;
    padding: 0 10px 8px;
  }

  .emu-root.workspace > .controls {
    grid-area: controls;
    align-content: center;
    padding: 8px;
  }

  .speeds {
    display: flex;
    gap: 2px;
  }

  .controls button,
  .gpu-actions button,
  .pad button {
    background: var(--bg-3);
    border: 1px solid var(--border);
    color: var(--text-1);
    border-radius: var(--radius-sm);
    padding: 4px 8px;
    font-size: 10px;
  }

  .pad button {
    min-width: 44px;
    min-height: 44px;
    font-size: 12px;
  }

  .controls button:focus-visible,
  .pad button:focus-visible,
  canvas:focus-visible {
    outline: 2px solid var(--tier-stormborn);
    outline-offset: 2px;
  }

  .controls button:disabled,
  .gpu-actions button:disabled {
    cursor: not-allowed;
    opacity: 0.5;
  }

  .controls button:hover,
  .gpu-actions button:hover,
  .pad button:hover {
    border-color: var(--accent);
    color: var(--text-0);
  }

  .controls button.active,
  .gpu-actions button.active {
    border-color: var(--accent);
    color: var(--text-0);
    background: var(--bg-2);
  }

  .pad {
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 12px;
    padding: 0 10px 8px;
  }

  .emu-root.workspace > .pad {
    grid-area: pad;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 8px;
    padding: 8px;
  }

  .emu-root.workspace .faces {
    width: 100%;
  }

  .dpad {
    display: grid;
    grid-template-columns: repeat(3, 44px);
    grid-template-rows: repeat(3, 44px);
    gap: 2px;
  }

  .dpad .up {
    grid-area: 1 / 2;
  }
  .dpad .left {
    grid-area: 2 / 1;
  }
  .dpad .down {
    grid-area: 3 / 2;
  }
  .dpad .right {
    grid-area: 2 / 3;
  }

  .faces {
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    gap: 3px;
    flex: 1;
  }

  .legend {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 10px;
    padding: 0 10px 8px;
    font-size: 9px;
    color: var(--text-2);
  }

  .emu-root.workspace > .legend {
    grid-area: legend;
    padding: 4px 8px 8px;
  }

  .legend kbd {
    font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
    background: var(--bg-2);
    border: 1px solid var(--border);
    border-radius: 3px;
    padding: 1px 4px;
    margin-right: 4px;
    color: var(--text-1);
  }

  .gpu {
    border-top: 1px solid var(--border);
    padding-top: 8px;
  }

  .emu-root.workspace > .gpu {
    grid-area: gpu;
    min-width: 0;
    max-height: 25vh;
    overflow: auto;
  }

  .gpu summary {
    padding: 0 10px 8px;
    color: var(--text-2);
    cursor: pointer;
    font-size: 10px;
    font-weight: 600;
  }

  .gpu summary:focus-visible {
    outline: 2px solid var(--tier-stormborn);
    outline-offset: 2px;
  }

  .gpu table {
    width: calc(100% - 20px);
    margin: 0 10px 10px;
    border-collapse: collapse;
    font-size: 10px;
  }

  .gpu th {
    text-align: left;
    font-weight: 500;
    color: var(--text-2);
    padding: 3px 8px 3px 0;
    white-space: nowrap;
    vertical-align: top;
  }

  .gpu td {
    color: var(--text-1);
    padding: 3px 0;
    font-variant-numeric: tabular-nums;
  }

  .gpu td.warn {
    color: var(--gold);
  }

  .gpu td em {
    color: var(--text-2);
  }

  .errors {
    margin-top: auto;
    padding: 8px 10px;
    border-top: 1px solid var(--border);
    font-size: 10px;
    line-height: 1.5;
  }

  .emu-root.workspace > .errors {
    grid-area: errors;
    margin-top: 0;
  }

  .err {
    color: var(--danger);
    font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
  }

  .note {
    color: var(--text-2);
  }
</style>
