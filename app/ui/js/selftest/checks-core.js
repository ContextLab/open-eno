// Checks of the link between page and backend, the no-network policy and the fonts.
import { expect, invoke, listen, register, sleep } from "./run.js";

/** A 2 by 2 PNG drawn here, so the backend is sent a real picture. */
function probePng() {
  const canvas = document.createElement("canvas");
  canvas.width = 2;
  canvas.height = 2;
  const ctx = canvas.getContext("2d");
  ctx.fillStyle = "#121826";
  ctx.fillRect(0, 0, 2, 2);
  return canvas.toDataURL("image/png");
}

register("invoke_round_trip", async () => {
  const png = probePng();
  const bytes = await invoke("selftest_save_png", { name: "probe", dataUrl: png });
  expect(bytes > 0, "the backend wrote nothing", { bytes });
  let refused = false;
  try {
    await invoke("selftest_save_png", { name: "../probe", dataUrl: png });
  } catch {
    refused = true;
  }
  expect(refused, "a name with a path in it was accepted");
  return { bytes, bad_name_refused: refused };
});

register("ui_files_whole", async () => {
  // Every file of the UI held in the program, read back by the backend as the web view would be
  // given it. A damaged one is named; the test compares the lengths with the files on disk.
  const held = await invoke("selftest_assets");
  expect(held.damaged.length === 0, "the program holds a damaged copy of a UI file", held);
  expect(held.files.length > 20, "too few files are held", { files: held.files.length });
  return held;
});

register("events_arrive", async () => {
  const seen = [];
  const times = [];
  const stop = await listen("selftest-tick", (event) => {
    seen.push(event.payload.i);
    times.push(performance.now());
  });
  const sent = 100;
  const started = performance.now();
  await invoke("selftest_burst", { count: sent, perSecond: 20 });
  // The sender sleeps between events, so on a busy machine the burst takes longer than its
  // nominal 5 s. Wait until every event is here, for 15 s at most.
  while (seen.length < sent && performance.now() - started < 15000) await sleep(100);
  await sleep(300);
  stop();
  const gaps = times
    .slice(1)
    .map((t, k) => t - times[k])
    .sort((a, b) => a - b);
  const info = {
    sent,
    received: seen.length,
    in_order: seen.every((i, k) => k === 0 || i > seen[k - 1]),
    median_gap_ms: gaps.length ? Math.round(gaps[Math.floor(gaps.length / 2)] * 10) / 10 : null,
    largest_gap_ms: gaps.length ? Math.round(gaps[gaps.length - 1] * 10) / 10 : null,
    burst_took_ms: times.length ? Math.round(times[times.length - 1] - started) : null,
  };
  expect(info.received >= 99 && info.in_order, "events were lost or out of order", info);
  return info;
});

register("outside_request_blocked", async () => {
  const target = "https://example.invalid/";
  let violation = null;
  const note = (event) => {
    // Only a block of this very request counts.
    if (event.blockedURI.startsWith("https://example.invalid")) {
      violation = { blocked_uri: event.blockedURI, directive: event.effectiveDirective };
    }
  };
  document.addEventListener("securitypolicyviolation", note);
  let rejected = false;
  try {
    await fetch(target);
  } catch {
    rejected = true;
  }
  await sleep(200);
  document.removeEventListener("securitypolicyviolation", note);
  const info = { rejected, violation_seen: violation !== null, ...(violation ?? {}) };
  expect(
    rejected && violation !== null && violation.directive === "connect-src",
    "the request was not stopped by the policy",
    info,
  );
  return info;
});

register("fonts_loaded", async () => {
  const families = { Inter: "400 17px Inter", "Bricolage Grotesque": '600 44px "Bricolage Grotesque"' };
  const info = {};
  for (const [family, spec] of Object.entries(families)) {
    const faces = await document.fonts.load(spec);
    info[family] = { faces: faces.length, check: document.fonts.check(spec) };
  }
  expect(
    Object.values(info).every((f) => f.faces > 0 && f.check),
    "a font did not load",
    info,
  );
  return info;
});
