// Seeded random numbers (mulberry32). The same seed gives the same sequence in the page and in
// the worklet, so a session's sound can be rendered again from its seed.

/** A function returning the next number in 0 to 1 (1 excluded) of the sequence for `seed`. */
export function rng(seed) {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) | 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}
