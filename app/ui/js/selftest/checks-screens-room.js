// A window asked to be higher than the screen has room for: the system gives less, and the
// run must know it (`cramped`), since a picture of the page is then lower than was asked.
// This is what a CI runner with a small display does to the usual sizes.
import { app, room, size, snap } from "./drive.js";
import { register } from "./run.js";

register(
  "room",
  async () => {
    await app().ready;
    await size(1280, 800);
    const info = { usual: await room() };
    info.asked = Math.min(2000, info.usual.work[3] + 300);
    await size(1280, info.asked);
    info.too_high = await room();
    const shot = await snap("room_too_high");
    info.device_pixel_ratio = shot.device_pixel_ratio;
    info.picture = [shot.width, shot.height];
    await size(1280, 800);
    info.usual_again = await room();
    return info;
  },
  60000,
);
