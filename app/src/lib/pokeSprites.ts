// Resolves a species identifier (name OR national dex number - the live
// bridge only has a dex number, debug-mock data uses names) to a display name
// and a Gen 5 (Black/White) battle-sprite image URL via the public PokeAPI.
// We fetch at runtime rather than bundling sprite files so no copyrighted
// artwork ends up committed to the repo (see PROJECT_BRIEF.MD "avoid official
// artwork" note) - the tradeoff is a network dependency, offset by caching
// resolved data in localStorage (species->data mapping is static).

const CACHE_KEY = "shimmerogue:species-cache:v2";

interface SpeciesData {
  name: string | null;
  spriteUrl: string | null;
}

type SpeciesCache = Record<string, SpeciesData>;

function loadCache(): SpeciesCache {
  try {
    const raw = localStorage.getItem(CACHE_KEY);
    return raw ? JSON.parse(raw) : {};
  } catch {
    return {};
  }
}

function saveCache(cache: SpeciesCache) {
  try {
    localStorage.setItem(CACHE_KEY, JSON.stringify(cache));
  } catch {
    // Storage full or unavailable - cache is a pure optimization, safe to drop.
  }
}

function slugify(species: string): string {
  return species
    .trim()
    .toLowerCase()
    .replace(/[.'’]/g, "")
    .replace(/\s+/g, "-");
}

const memoryCache = new Map<string, Promise<SpeciesData>>();

function fetchSpeciesData(species: string | null | undefined): Promise<SpeciesData> {
  const empty: SpeciesData = { name: null, spriteUrl: null };
  if (!species) return Promise.resolve(empty);
  const slug = slugify(species);

  const inflight = memoryCache.get(slug);
  if (inflight) return inflight;

  const persisted = loadCache();
  if (slug in persisted) {
    const cached = Promise.resolve(persisted[slug]);
    memoryCache.set(slug, cached);
    return cached;
  }

  const fetched = (async () => {
    try {
      const res = await fetch(`https://pokeapi.co/api/v2/pokemon/${slug}`);
      if (!res.ok) throw new Error(`PokeAPI ${res.status}`);
      const data = await res.json();
      const genV = data?.sprites?.versions?.["generation-v"]?.["black-white"];
      const result: SpeciesData = {
        name: typeof data?.name === "string" ? data.name : null,
        spriteUrl: genV?.animated?.front_default ?? genV?.front_default ?? data?.sprites?.front_default ?? null,
      };
      const cache = loadCache();
      cache[slug] = result;
      saveCache(cache);
      return result;
    } catch {
      return empty;
    }
  })();

  memoryCache.set(slug, fetched);
  return fetched;
}

/** Returns a Gen 5 battle-sprite URL for the species, or null if unresolved
 * (unknown species, offline, API error). Safe to call repeatedly - resolved
 * data is cached in memory and localStorage. */
export function spriteUrl(species: string | null | undefined): Promise<string | null> {
  return fetchSpeciesData(species).then((d) => d.spriteUrl);
}

/** Resolves a display name for the species. Needed because the live memory
 * bridge only has a national dex *number* (e.g. "501"), not a name - pass
 * that straight through here (PokeAPI accepts numeric IDs) to get "oshawott"
 * back. Falls back to the input unchanged if resolution fails, so an already
 * human-readable name (e.g. from debug/mock triggers) passes through as-is. */
export async function speciesDisplayName(species: string | null | undefined): Promise<string | null> {
  if (!species) return null;
  const { name } = await fetchSpeciesData(species);
  if (!name) return species;
  return name.charAt(0).toUpperCase() + name.slice(1);
}
