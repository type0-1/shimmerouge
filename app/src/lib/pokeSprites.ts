// Resolves a species name to a Gen 5 (Black/White) battle-sprite image URL via
// the public PokeAPI. We fetch at runtime rather than bundling sprite files so
// no copyrighted artwork ends up committed to the repo (see PROJECT_BRIEF.MD
// "avoid official artwork" note) - the tradeoff is a network dependency, offset
// by caching resolved URLs in localStorage (species->sprite mapping is static).

const CACHE_KEY = "shimmerogue:sprite-cache:v1";

type SpriteCache = Record<string, string | null>;

function loadCache(): SpriteCache {
  try {
    const raw = localStorage.getItem(CACHE_KEY);
    return raw ? JSON.parse(raw) : {};
  } catch {
    return {};
  }
}

function saveCache(cache: SpriteCache) {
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

const memoryCache = new Map<string, Promise<string | null>>();

/** Returns a Gen 5 battle-sprite URL for the species, or null if unresolved
 * (unknown species, offline, API error). Safe to call repeatedly - resolved
 * URLs are cached in memory and localStorage. */
export function spriteUrl(species: string | null | undefined): Promise<string | null> {
  if (!species) return Promise.resolve(null);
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
      const url: string | null =
        genV?.animated?.front_default ?? genV?.front_default ?? data?.sprites?.front_default ?? null;
      const cache = loadCache();
      cache[slug] = url;
      saveCache(cache);
      return url;
    } catch {
      return null;
    }
  })();

  memoryCache.set(slug, fetched);
  return fetched;
}
