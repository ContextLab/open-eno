// A counter for the self-test, not the sound engine. Loaded into the audio worklet's scope after
// the engine's modules, it counts every call it can see that makes an array, a typed array, a
// set or a map, or that may grow one. A second processor reports the count while a render runs.
//
// What it cannot see: array and object literals, closures, strings, and whatever the JavaScript
// runtime allocates for itself.

const counts = {};
let total = 0;
const hit = (name) => {
  total += 1;
  counts[name] = (counts[name] ?? 0) + 1;
};

for (const name of [
  "Float32Array",
  "Float64Array",
  "Int8Array",
  "Uint8Array",
  "Int16Array",
  "Uint16Array",
  "Int32Array",
  "Uint32Array",
  "Array",
  "ArrayBuffer",
  "Set",
  "Map",
  "WeakMap",
  "WeakSet",
]) {
  const real = globalThis[name];
  globalThis[name] = new Proxy(real, {
    construct(target, args, newTarget) {
      hit(`new ${name}`);
      return Reflect.construct(target, args, newTarget === globalThis[name] ? target : newTarget);
    },
    apply(target, self, args) {
      hit(`${name}()`);
      return Reflect.apply(target, self, args);
    },
  });
}

function wrap(owner, ownerName, names) {
  for (const name of names) {
    const real = owner[name];
    if (typeof real !== "function") continue;
    owner[name] = function counted(...args) {
      hit(`${ownerName}.${name}`);
      return real.apply(this, args);
    };
  }
}

const arrayMakers = ["filter", "map", "slice", "concat", "splice", "flat", "flatMap", "push", "unshift", "toSorted", "toReversed"];
wrap(Array.prototype, "Array.prototype", arrayMakers);
wrap(Object.getPrototypeOf(Int8Array.prototype), "TypedArray.prototype", ["subarray", "slice", "map", "filter"]);
wrap(Object, "Object", ["keys", "values", "entries", "fromEntries", "assign", "create"]);
wrap(Object.getPrototypeOf(Int8Array), "TypedArray", ["from", "of"]);

class AllocationReader extends AudioWorkletProcessor {
  constructor() {
    super();
    this.port.postMessage({ type: "ready" });
    this.blocks = 0;
    this.first = null;
    // Two calls made on purpose, so that a count of at least two shows the counter counts.
    this.proof = new Float64Array(1);
    [].push(this.proof);
    this.every = Math.max(1, Math.round(sampleRate / 128 / 4));
  }

  process() {
    // The count as the first block of the render begins: everything before it is start-up.
    if (this.first === null) this.first = total;
    this.blocks += 1;
    if (this.blocks % this.every === 0) {
      this.port.postMessage({
        type: "allocations",
        t: currentFrame / sampleRate,
        at_start: this.first,
        total,
        counts: { ...counts },
      });
    }
    return true;
  }
}

registerProcessor("selftest-alloc-reader", AllocationReader);
