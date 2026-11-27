// Client for the embedded melonDS core (the `emu_*` Tauri commands).
//
// Deliberately separate from `appStore.ts`: that file is the RetroArch-backed
// live panel, this is the embedded emulator, and the two share no state. The
// only thing they have in common is the `invoke` import.

import { invoke } from "@tauri-apps/api/core";

export interface EmuStatus {
  alive: boolean;
  romLoaded: boolean;
  paused: boolean;
  speed: number;
  fps: number;
  frameCount: number;
  frameSeq: number;
  gameCode: string;
  romPath: string | null;
  lastError: string | null;
  frameWidth: number;
  frameHeight: number;
}

export interface GpuProbe {
  frame: number;
  dispcntA: number;
  dispcntB: number;
  objExtpalA: boolean;
  objExtpalB: boolean;
  bgExtpalA: boolean;
  bgExtpalB: boolean;
  objEnabledA: boolean;
  objEnabledB: boolean;
  sampleFrames: number;
  paletteChurnBytes: number;
  objAChurnBytes: number;
  peakFrameChurnBytes: number;
  activeSpritesA: number;
  activeSpritesB: number;
  large4bppBanksA: number[];
  error: string | null;
}

export const emptyStatus: EmuStatus = {
  alive: false,
  romLoaded: false,
  paused: false,
  speed: 1,
  fps: 0,
  frameCount: 0,
  frameSeq: 0,
  gameCode: "",
  romPath: null,
  lastError: null,
  frameWidth: 256,
  frameHeight: 384,
};

// ---- lifecycle ------------------------------------------------------------

export const emuStart = (romPath?: string, savePath?: string) =>
  invoke<EmuStatus>("emu_start", { romPath, savePath });
export const emuStop = () => invoke<EmuStatus>("emu_stop");
export const emuStatus = () => invoke<EmuStatus>("emu_status");
export const emuDefaultRomPath = () => invoke<string | null>("emu_default_rom_path");
export const openEmulatorWindow = () => invoke<void>("open_emulator_window");

// ---- run control ----------------------------------------------------------

export const emuSetPaused = (paused: boolean) => invoke<void>("emu_set_paused", { paused });
export const emuSetSpeed = (speed: number) => invoke<void>("emu_set_speed", { speed });
export const emuStep = (frames: number) => invoke<number>("emu_step", { frames });
export const emuTap = (token: string, hold = 4, release = 16, repeat = 1) =>
  invoke<number>("emu_tap", { token, hold, release, repeat });
export const emuFlushSave = () => invoke<void>("emu_flush_save");

// ---- input ----------------------------------------------------------------

export const emuKey = (token: string, pressed: boolean) =>
  invoke<void>("emu_key", { token, pressed });
export const emuClearKeys = () => invoke<void>("emu_clear_keys");
export const emuHeldKeys = () => invoke<string[]>("emu_held_keys");
export const emuTouch = (x: number, y: number) => invoke<void>("emu_touch", { x, y });
export const emuReleaseTouch = () => invoke<void>("emu_release_touch");

// ---- gpu / recolor --------------------------------------------------------

export const emuProbe = (sampleFrames = 120) => invoke<GpuProbe>("emu_probe", { sampleFrames });
export const emuFloodPalette = (enabled: boolean) =>
  invoke<void>("emu_flood_palette", { enabled });
export const emuSetPaletteOverride = (
  bank: number | null,
  rgb: [number, number, number] = [255, 0, 255],
  engineB = false,
) =>
  invoke<void>("emu_set_palette_override", {
    bank,
    engineB,
    r: rgb[0],
    g: rgb[1],
    b: rgb[2],
  });
export const emuReadMainRam = (addr: number, len: number) =>
  invoke<number[]>("emu_read_main_ram", { addr, len });

// ---- video ----------------------------------------------------------------

/** Byte length of the header `emu_frame` puts ahead of the pixels. */
export const FRAME_HEADER_BYTES = 16;

export interface Frame {
  seq: number;
  width: number;
  height: number;
  /**
   * `null` when the caller's `sinceSeq` was already current.
   *
   * Pinned to `ArrayBuffer` rather than the default `ArrayBufferLike`, because
   * `ImageData` refuses a view that might be backed by a `SharedArrayBuffer`.
   */
  pixels: Uint8ClampedArray<ArrayBuffer> | null;
}

/**
 * Fetches the newest frame, or just its header if `sinceSeq` is already the
 * current sequence number.
 *
 * `emu_frame` returns a genuine binary IPC body, so this arrives as an
 * ArrayBuffer with no base64 round trip. Passing the last-drawn sequence
 * number back matters because requestAnimationFrame (60 or 120 Hz) beats
 * against the DS's 59.8261 Hz, so a steady fraction of polls land on a frame
 * we already have; those cost 16 bytes instead of 384KB.
 */
export async function emuFrame(sinceSeq: number): Promise<Frame> {
  const raw = await invoke<ArrayBuffer | Uint8Array>("emu_frame", { sinceSeq });
  // Tauri hands raw bodies back as ArrayBuffer on some platforms and as a
  // Uint8Array on others; normalise before reading the header.
  const buf: ArrayBuffer =
    raw instanceof ArrayBuffer
      ? raw
      : (raw.buffer.slice(raw.byteOffset, raw.byteOffset + raw.byteLength) as ArrayBuffer);
  const view = new DataView(buf);
  if (view.byteLength < FRAME_HEADER_BYTES) {
    throw new Error(`short frame response: ${view.byteLength} bytes`);
  }
  // BigInt because the sequence number is a u64. Converting to Number is safe
  // for any realistic session: 2^53 frames at 60fps is ~4.7 million years.
  const seq = Number(view.getBigUint64(0, true));
  const width = view.getUint32(8, true);
  const height = view.getUint32(12, true);
  const hasPixels = view.byteLength > FRAME_HEADER_BYTES;
  return {
    seq,
    width,
    height,
    pixels: hasPixels
      ? new Uint8ClampedArray(buf, FRAME_HEADER_BYTES, width * height * 4)
      : null,
  };
}

// ---- key bindings (display only; the mapping itself lives in Rust) --------

/**
 * For the on-screen legend. The authoritative mapping is
 * `src-tauri/src/embedded/input.rs`; duplicating it here as data risks drift,
 * so this is labels only and the backend still decides what each code does.
 */
export const KEY_LEGEND: { keys: string; button: string }[] = [
  { keys: "Arrows", button: "D-pad" },
  { keys: "X", button: "A" },
  { keys: "Z", button: "B" },
  { keys: "S", button: "X" },
  { keys: "A", button: "Y" },
  { keys: "Q / W", button: "L / R" },
  { keys: "Enter", button: "Start" },
  { keys: "Backspace", button: "Select" },
];

/**
 * Codes the emulator consumes, so the page knows which keystrokes to
 * `preventDefault`.
 *
 * This is *not* a second copy of the mapping -- it says nothing about which DS
 * button each code drives, only that the browser should stop doing its own
 * thing with it (arrows scroll, Backspace navigates back, Enter submits).
 * Rust still decides what each code means, and an unbound code sent anyway is
 * harmlessly ignored there.
 */
export const BOUND_CODES = new Set([
  "ArrowUp",
  "ArrowDown",
  "ArrowLeft",
  "ArrowRight",
  "KeyX",
  "KeyZ",
  "KeyS",
  "KeyA",
  "KeyQ",
  "KeyW",
  "Enter",
  "NumpadEnter",
  "Backspace",
  "ShiftRight",
]);

/** Buttons the on-screen pad offers, as `emu_key` tokens. */
export const PAD_BUTTONS = [
  "up",
  "down",
  "left",
  "right",
  "a",
  "b",
  "x",
  "y",
  "l",
  "r",
  "start",
  "select",
] as const;
