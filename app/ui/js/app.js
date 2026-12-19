// The app: shared state and the switch between screens.
export function mountApp(root, { still = false } = {}) {
  let screen = "start";
  root.dataset.screen = screen;
  const app = {
    state: { still },
    screen: () => screen,
    go(next) {
      screen = next;
      root.dataset.screen = screen;
    },
    dispose() {
      root.replaceChildren();
    },
  };
  return app;
}
