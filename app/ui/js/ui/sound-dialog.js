// The sound settings of the running session: the sound panel in a dialog, with the kind
// locked. What changes is heard at once and kept for the next session of the kind.
import { controlFromMetrics } from "../sound/control.js";
import { createSoundPanel } from "../sound/panel.js";
import { WORDS } from "../wording.js";
import { openDialog } from "./dialog.js";

export function createSoundDialog(app, { onClose } = {}) {
  const session = app.state.session;
  const kind = session?.kind === "meditation" ? "meditation" : (app.state.ui.kind === "meditation" ? "meditation" : "focus");
  let stop = null;
  let panel = null;
  const dialog = openDialog({
    name: "sound",
    title: WORDS.session.sound_settings,
    wide: true,
    onClose: () => {
      stop?.();
      panel?.dispose();
      onClose?.();
    },
  });
  const ui = app.state.ui;
  const lines = session?.lines ?? [];
  panel = createSoundPanel(dialog.body, {
    kind,
    lockKind: Boolean(session?.live),
    settings: app.soundSettings(kind),
    volume: ui.volume,
    muted: ui.muted,
    saved: ui.sound_presets,
    control: lines.length ? controlFromMetrics(lines[lines.length - 1], kind) : undefined,
    onSettings: (settings) => {
      const of = settings.kind === "meditation" ? "meditation" : "focus";
      if (session?.live && session.music) app.sound.apply(settings);
      app.saveUi({ sound: { ...app.state.ui.sound, [of]: settings } });
    },
    onVolume: (volume) => {
      app.sound.setVolume(volume);
      app.saveUi({ volume });
    },
    onMuted: (muted) => {
      app.sound.setMuted(muted);
      app.saveUi({ muted });
    },
    onSaved: (saved) => app.saveUi({ sound_presets: saved }),
  });
  stop = app.subscribe((topic, detail) => {
    if (topic === "metrics") panel.set({ control: controlFromMetrics(detail, kind) });
    else if (topic === "settings") panel.set({ volume: app.state.ui.volume, muted: app.state.ui.muted });
  });
  return { ...dialog, panel };
}
