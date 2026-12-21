// The only module that touches the app framework: commands to the Rust side and its events.
//
// `routes` replaces single commands by functions. The self-test page uses it for the two
// commands that show a system panel (the folder chooser and the save panel), which no test
// can press: its routes call the backend's self-test commands, which do what the real ones do
// once a person has chosen.
let routes = {};

export function setRoutes(next) {
  routes = next ?? {};
}

/** Call a command of the Rust side. A refusal rejects with one sentence a user can read. */
export function call(command, args) {
  const route = routes[command];
  if (route) return Promise.resolve().then(() => route(args ?? {}));
  return window.__TAURI__.core.invoke(command, args);
}

// A self-test holds the page back with this: while it is set, events that arrive are dropped
// as a page that was frozen never gets them. Nothing in the app sets it, and it does nothing
// outside a self-test page (one whose `<html>` says so): in the app's own page it cannot be
// set at all.
const SELFTEST = document.documentElement.hasAttribute("data-selftest");
let held = false;

export function setHeld(on) {
  held = SELFTEST && Boolean(on);
}

/** Listen to an event of the Rust side; returns a function that stops listening. */
export function on(event, fn) {
  let stopped = false;
  let unlisten = null;
  window.__TAURI__.event
    .listen(event, (e) => {
      if (!stopped && !held) fn(e.payload);
    })
    .then((stop) => {
      unlisten = stop;
      if (stopped) stop();
    });
  return () => {
    stopped = true;
    if (unlisten) unlisten();
  };
}

/** The app's version, as the program reports it. */
export function version() {
  return window.__TAURI__.app.getVersion();
}
