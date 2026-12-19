// Every sentence and label a user reads.
//
// DRAFT, awaiting the owner. The wording says what was computed from the signal; it does not
// say that a mental state was measured. The sentences that use "focus" and "calm" are the
// owner's to approve.

export const WORDS = {
  sound: {
    title: "Sound settings",
    presets: {
      deep_work: "Deep work",
      glass_study: "Glass study",
      light_pulse: "Light pulse",
      organ_morning: "Organ morning",
      singing_bowls: "Singing bowls",
      night_rain: "Night rain",
    },
    groups: {
      presets: "Presets",
      sound: "Sound",
      melody: "Melody and pulse",
      beat: "Beat between the ears",
      bed: "Background",
      following: "Following the signal",
      volume: "Volume",
    },
    labels: {
      kind: "Session kind",
      preset: "Preset",
      preset_none: "Your own settings",
      save_name: "Name for these settings",
      save: "Save as a preset",
      delete: "Delete this preset",
      palette: "Palette",
      key: "Key",
      scale: "Scale",
      pad_register: "Pad register",
      chord_seconds: "Time between chords",
      tone: "Tone, dark to bright",
      width: "Width",
      reverb: "Reverb",
      melody_on: "Melody",
      melody_density: "Melody density",
      melody_register: "Melody register",
      pulse: "Pulse",
      tempo: "Tempo",
      pulse_level: "Pulse level",
      beat_mode: "Beat",
      beat_hz: "Beat frequency",
      beat_level: "Level of the tone",
      bed: "Background sound",
      bed_level: "Background level",
      follow: "How strongly the sound follows",
      follow_targets: "What follows",
      volume: "Volume",
      muted: "Mute",
    },
    choices: {
      kind: { focus: "Focus", meditation: "Meditation" },
      palette: { warm: "Warm", glass: "Glass", organ: "Organ", bowls: "Bowls", pulse: "Pulse" },
      scale: {
        ionian: "Major",
        lydian: "Lydian",
        mixolydian: "Mixolydian",
        dorian: "Dorian",
        aeolian: "Minor",
        majpent: "Major pentatonic",
        minpent: "Minor pentatonic",
      },
      register: { "-1": "Low", 0: "Middle", 1: "High" },
      pulse: { off: "Off", soft: "Soft" },
      beat_mode: { off: "Off", binaural: "Binaural", isochronic: "Isochronic" },
      bed: {
        none: "None",
        white: "White noise",
        pink: "Pink noise",
        brown: "Brown noise",
        rain: "Rain",
        ocean: "Ocean",
      },
      follow_targets: {
        brightness: "Brightness",
        density: "Melody density",
        width: "Width",
        beat: "Beat frequency",
        bed: "Background level",
      },
    },
    keys: ["C", "C♯", "D", "E♭", "E", "F", "F♯", "G", "A♭", "A", "B♭", "B"],
    units: { seconds: "s", hz: "Hz", tempo: "beats a minute", percent: "%" },
    beat_note:
      "Binaural needs headphones: each ear is given a slightly different tone. Isochronic also works on speakers: the level of one tone rises and falls.",
    following_note: {
      focus:
        "Once a second the app computes a focus index from the signal and compares it with this session's baseline. A higher number makes the sound brighter and busier. It is a number computed from the signal, not a reading of your state of mind.",
      meditation:
        "Once a second the app computes a calm index from the signal and compares it with this session's baseline. A higher number makes the sound darker and sparser. It is a number computed from the signal, not a reading of your state of mind.",
    },
    volume_note:
      "The app limits the digital signal. It cannot know how loud that is in your headphones, so start low.",
    shipped_name_taken: "That name belongs to a preset that comes with the app. Choose another name.",
    name_length: "A preset name needs 1 to 40 characters.",
    preset_saved: "Saved.",
    preset_deleted: "Deleted.",
  },
};
