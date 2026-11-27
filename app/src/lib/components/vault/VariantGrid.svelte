<script lang="ts">
  import { VARIANT_TIERS } from "$lib/types";
  import type { VaultData } from "$lib/types";
  import { tierInfo } from "$lib/tierInfo";
  import SpeciesSprite from "../SpeciesSprite.svelte";

  let { data }: { data: VaultData } = $props();

  const byTier = $derived(() => {
    const map = new Map<string, VaultData["variantsFound"]>();
    for (const tier of VARIANT_TIERS) map.set(tier, []);
    for (const v of data.variantsFound) {
      map.get(v.tier)?.push(v);
    }
    return map;
  });
</script>

<section class="variants">
  <h2>Variants Found</h2>
  <div class="grid">
    {#each VARIANT_TIERS as tier (tier)}
      {@const info = tierInfo(tier)}
      {@const found = byTier().get(tier) ?? []}
      <div class="tile {found.length > 0 ? info.cssClass : 'unfound'}">
        <div class="tier-name" style="color:{info.color}">{info.label}</div>
        {#if found.length > 0}
          <div class="species-list">
            {#each found as f (f.species + f.foundAt)}
              <div class="species">
                <SpeciesSprite species={f.species} size={20} glowColor={info.color} />
                {f.species}
              </div>
            {/each}
          </div>
          <div class="count">{found.length} found</div>
        {:else}
          <div class="silhouette">?</div>
          <div class="count muted">Not yet found</div>
        {/if}
      </div>
    {/each}
  </div>
</section>

<style>
  .variants {
    margin-bottom: 24px;
  }

  h2 {
    font-size: 13px;
    text-transform: uppercase;
    letter-spacing: 0.06em;
    color: var(--text-2);
    margin: 0 0 10px;
  }

  .grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(140px, 1fr));
    gap: 10px;
  }

  .tile {
    background: var(--bg-2);
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    padding: 14px 10px;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    text-align: center;
    min-height: 120px;
  }

  .tile.unfound {
    opacity: 0.55;
    border-style: dashed;
  }

  .tier-name {
    font-weight: 700;
    font-size: 12px;
    text-transform: uppercase;
    letter-spacing: 0.03em;
  }

  .species-list {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .species {
    display: flex;
    align-items: center;
    gap: 5px;
    font-size: 11px;
    color: var(--text-0);
  }

  .silhouette {
    width: 34px;
    height: 34px;
    border-radius: 50%;
    background: #000000a0;
    display: flex;
    align-items: center;
    justify-content: center;
    color: var(--text-2);
    font-size: 16px;
  }

  .count {
    font-size: 10px;
    color: var(--text-2);
  }

  .count.muted {
    color: #55546a;
  }
</style>
