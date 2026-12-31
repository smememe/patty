// The sounds a button can play. They are played by the main page, over whatever music is on.

import { tr } from './i18n.js?v=16b6a90e';

/** As the list shows them; the groups have no names, only a gap. `id` is also the file name and what the settings keep. */
export const SOUND_GROUPS = [
  [
    { id: 'ode', icon: 'note', name: tr('歓喜の歌'), file: 'ode.m4a', song: true },
    { id: 'wedding', icon: 'note', name: tr('結婚行進曲'), file: 'wedding.m4a', song: true },
  ],
  [
    { id: 'fanfare', icon: 'trumpet', name: tr('ファンファーレ'), file: 'fanfare.m4a', single: true },
    { id: 'drumroll', icon: 'drum', name: tr('ドラムロール'), file: 'drumroll.m4a', single: true },
    { id: 'drumrollPlus', icon: 'drum-burst', name: tr('ドラムロール+'), file: 'drumrollPlus.m4a', single: true },
  ],
  [
    { id: 'clap', icon: 'clap', name: tr('クラップ'), file: 'clap.wav' },
    { id: 'clapPlus', icon: 'hand-clap', name: tr('クラップ+'), file: 'clapPlus.wav' },
    { id: 'crash', icon: 'cymbal', name: tr('シャーン'), file: 'crash.wav' },
    { id: 'shaker', icon: 'hi-hat', name: tr('シャッ'), file: 'shaker.wav' },
    { id: 'thud', icon: 'impact', name: tr('ドスン'), file: 'thud.wav' },
  ],
];
export const SOUNDS = SOUND_GROUPS.flat();
export const soundById = id => SOUNDS.find(s => s.id === id) ?? null;

export const VOLUME_DEFAULT = 50;
/** 0 to 100, as the slider has it; anything else is the default. */
export const readVolume = v => (Number.isFinite(v) && v >= 0 && v <= 100 ? v : VOLUME_DEFAULT);

/** The audio device is let go after this, as an open one keeps the computer awake. */
const IDLE_MS = 5000;
const FADE_S = 0.06;

/**
 * Plays by id. A song stops when pressed again, a fanfare or roll starts over, and the short ones pile up.
 * `context()` makes the AudioContext, `load(file)` gives the bytes, `volume()` is 0 to 100.
 */
export function soundPlayer({ context, load, volume, setTimer = setTimeout, clearTimer = clearTimeout }) {
  let audio = null, out = null, idle = null;
  const buffers = new Map();
  const playing = new Set(); // { sound, source, gain, tried }; tried: heard while choosing, not by a button
  const asked = new Map(); // id -> { tried }, what is being loaded, so that a second press meanwhile stops a song

  const bufferOf = sound => {
    if (!buffers.has(sound.id)) {
      const made = load(sound.file).then(bytes => audio.decodeAudioData(bytes));
      made.catch(() => buffers.delete(sound.id)); // the next press tries again
      buffers.set(sound.id, made);
    }
    return buffers.get(sound.id);
  };
  const level = () => (readVolume(volume()) / 100) ** 2; // squared, as the ear has it
  const rest = () => {
    clearTimer(idle);
    if (!playing.size && !asked.size) idle = setTimer(() => { audio.suspend(); }, IDLE_MS);
  };
  function stop(one) {
    const now = audio.currentTime;
    one.gain.gain.setValueAtTime(1, now);
    one.gain.gain.linearRampToValueAtTime(0, now + FADE_S);
    one.source.stop(now + FADE_S);
    playing.delete(one);
  }

  function open() {
    if (!audio) {
      audio = context();
      out = audio.createGain();
      out.connect(audio.destination);
    }
    clearTimer(idle);
    return audio.state === 'running' ? null : audio.resume();
  }

  /** Stops what `play` started, and what it is about to. */
  function silence() {
    asked.clear();
    [...playing].forEach(stop);
    if (audio) rest();
  }

  return {
    silence,
    /** One at a time while choosing; the song that sounds only stops. */
    async preview(id) {
      const same = soundById(id)?.song && (asked.has(id) || [...playing].some(p => p.sound.id === id));
      silence();
      if (!same) await this.play(id, true);
    },
    /** Something else was clicked: what was only heard while choosing ends, and what a button plays goes on. */
    endPreview() {
      for (const [id, token] of asked) if (token.tried) asked.delete(id);
      for (const p of [...playing]) if (p.tried) stop(p);
      if (audio) rest();
    },
    async play(id, tried = false) {
      const sound = soundById(id);
      if (!sound) throw new Error(tr('この音はありません'));
      const mine = [...playing].filter(p => p.sound === sound);
      // A song that is still loading to be tried gives way to the button.
      const loading = asked.get(id);
      if (sound.song && (mine.length || (loading && (tried || !loading.tried)))) {
        asked.delete(id);
        mine.forEach(stop);
        if (audio) rest();
        return;
      }
      const waking = open();
      // The song asked for last is the one that plays, whichever is loaded first.
      if (sound.song) for (const other of [...asked.keys()]) if (soundById(other).song) asked.delete(other);
      const token = { tried };
      asked.set(id, token);
      try {
        const [buffer] = await Promise.all([bufferOf(sound), waking]);
        if ((sound.song || tried || !asked.has(id)) && asked.get(id) !== token) return;
        // One long piece at a time, or they only make a noise together.
        for (const p of [...playing]) if (sound.song ? p.sound.song : sound.single && p.sound === sound) stop(p);
        out.gain.value = level();
        const source = audio.createBufferSource(), gain = audio.createGain();
        source.buffer = buffer;
        source.connect(gain).connect(out);
        const one = { sound, source, gain, tried };
        source.onended = () => { playing.delete(one); rest(); };
        playing.add(one);
        source.start();
      } finally {
        if (asked.get(id) === token) asked.delete(id);
        rest();
      }
    },
    /** The slider was moved: what is sounding follows. */
    setLevel() { if (out) out.gain.value = level(); },
  };
}
