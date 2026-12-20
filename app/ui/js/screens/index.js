// The screens and dialogs of the app, by name.
import { createAboutDialog } from "../ui/about-dialog.js";
import { createMessageDialog } from "../ui/message-dialog.js";
import { createSettingsDialog } from "../ui/settings-dialog.js";
import { createSoundDialog } from "../ui/sound-dialog.js";
import { createFit, createFitDialog } from "./fit.js";
import { createLog } from "./log.js";
import { createNetwork } from "./network.js";
import { createSession } from "./session.js";
import { createSummary } from "./summary.js";
import { createStart } from "./start.js";

export const SCREENS = {
  start: createStart,
  fit: createFit,
  session: createSession,
  summary: createSummary,
  network: createNetwork,
  log: createLog,
};

export const DIALOGS = {
  fit: createFitDialog,
  settings: createSettingsDialog,
  about: createAboutDialog,
  message: createMessageDialog,
  sound: createSoundDialog,
};
