// The keys within tiles that stand in lines, one Tab stop for all of them. Without the
// DOM and without run-time imports, so `node --test` can load it.

/** Where a key leads from the tile `at`; `null`: there is none that way, `undefined`: it is no key of theirs. */
export function tileAfter<T extends { offsetTop: number }>(tiles: readonly T[], at: number, key: string): T | null | undefined {
  const second = tiles.findIndex((tile) => tile.offsetTop > tiles[0]!.offsetTop);
  const columns = second < 0 ? tiles.length : second;
  const by: Record<string, number> = {
    ArrowLeft: at - 1, ArrowRight: at + 1, ArrowUp: at - columns, ArrowDown: at + columns, Home: 0, End: tiles.length - 1,
  };
  const next = by[key];
  return next === undefined ? undefined : (tiles[next] ?? null);
}
