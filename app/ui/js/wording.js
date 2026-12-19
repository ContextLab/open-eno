// Every sentence and label a user reads.
//
// DRAFT, awaiting the owner. The wording says what was computed from the signal; it does not
// say that a mental state was measured. The sentences that use "focus" and "calm" are the
// owner's to approve.

export const WORDS = {
  sound: {
    title: "Sound",
    presets: {
      deep_work: "Deep work",
      glass_study: "Glass study",
      light_pulse: "Light pulse",
      organ_morning: "Organ morning",
      singing_bowls: "Singing bowls",
      night_rain: "Night rain",
    },
    groups: {
      tone: "Tone",
      melody: "Melody",
      pulse: "Pulse",
      beat: "Beat between the ears",
      bed: "Background",
      following: "Following the signal",
    },
    labels: {
      kind: "Session kind",
      preset: "Preset",
      preset_none: "Your own settings",
      save_name: "Save these settings as",
      save: "Save",
      delete: "Delete this preset",
      delete_confirm: "Delete it",
      delete_cancel: "Keep it",
      palette: "Palette",
      key: "Key",
      scale: "Scale",
      pad_register: "Pad register",
      chord_seconds: "Time between chords",
      tone: "Tone",
      width: "Width",
      reverb: "Reverb",
      melody_on: "Play a melody",
      melody_density: "Melody density",
      melody_register: "Melody register",
      pulse: "Beat pulse",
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
      // The fifth palette is `pulse` in the settings; it is called Reed here because "Pulse" is
      // already the name of the beat that can be switched on.
      palette: { warm: "Warm", glass: "Glass", organ: "Organ", bowls: "Bowls", pulse: "Reed" },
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
    // The two ends of a slider whose value has no unit a person would know.
    ends: {
      tone: ["Darker", "Brighter"],
      width: ["Narrow", "Wide"],
      reverb: ["Dry", "Spacious"],
      melody_density: ["Sparse", "Busy"],
      pulse_level: ["Soft", "Strong"],
      beat_level: ["Soft", "Strong"],
      bed_level: ["Soft", "Strong"],
      follow: ["Not at all", "Closely"],
    },
    meter: {
      label: "The number being followed",
      ends: ["Below baseline", "Above baseline"],
      none: "No reading yet",
    },
    more_show: "More settings",
    more_hide: "Fewer settings",
    delete_question: "Delete this preset? It cannot be brought back.",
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
