<script lang="ts">
  import { onMount } from "svelte";
  import Panel from "$lib/components/Panel.svelte";
  import VaultPage from "$lib/components/vault/VaultPage.svelte";
  import EmulatorView from "$lib/components/emu/EmulatorView.svelte";

  // The main panel, the Vault and the Emulator are Tauri windows sharing one
  // SvelteKit SPA bundle, distinguished by window label rather than by
  // URL/route - this sidesteps dev-server vs. static-build URL differences
  // entirely.
  let windowLabel = $state<string | null>(null);

  onMount(async () => {
    const { getCurrentWindow } = await import("@tauri-apps/api/window");
    windowLabel = getCurrentWindow().label;
  });
</script>

{#if windowLabel === "vault"}
  <VaultPage />
{:else if windowLabel === "emu"}
  <EmulatorView />
{:else if windowLabel}
  <Panel />
{/if}
