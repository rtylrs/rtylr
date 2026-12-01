/**
 * Experiment: keep an iPhone Safari tab running while the phone is locked.
 *
 * iOS suspends a tab when the screen locks, so the page cannot start the bell
 * later. A media element that is still playing keeps the tab alive. This plays
 * one second of silence on a loop, started from the customer's tap, under the
 * playback audio session the alarm already sets. It pauses whatever else the
 * phone is playing, which is why it stays off until tested on real phones:
 * opening a page with ?keepalive=1 turns it on for this phone, ?keepalive=0
 * turns it off.
 */

export const KEEP_ALIVE_PARAM = 'keepalive';
const STORAGE_KEY = 'rennili_keepalive';

/** Reads ?keepalive=1|0, remembers the choice on this phone, and returns it. */
export function keepAliveWanted(search: string): boolean {
  const asked = new URLSearchParams(search).get(KEEP_ALIVE_PARAM);
  try {
    if (asked === '1') window.localStorage.setItem(STORAGE_KEY, '1');
    if (asked === '0') window.localStorage.removeItem(STORAGE_KEY);
    return window.localStorage.getItem(STORAGE_KEY) === '1';
  } catch {
    return asked === '1';
  }
}

let silentUri: string | null = null;

/** One second of 8 kHz, 8-bit mono silence as a WAV data URI. */
export function silentWavUri(): string {
  if (silentUri) return silentUri;
  const samples = 8000;
  const bytes = new Uint8Array(44 + samples);
  const view = new DataView(bytes.buffer);
  const ascii = (offset: number, text: string): void => {
    for (let i = 0; i < text.length; i++) bytes[offset + i] = text.charCodeAt(i);
  };
  ascii(0, 'RIFF');
  view.setUint32(4, 36 + samples, true);
  ascii(8, 'WAVE');
  ascii(12, 'fmt ');
  view.setUint32(16, 16, true);
  view.setUint16(20, 1, true); // PCM
  view.setUint16(22, 1, true); // mono
  view.setUint32(24, samples, true); // sample rate
  view.setUint32(28, samples, true); // byte rate
  view.setUint16(32, 1, true); // block align
  view.setUint16(34, 8, true); // bits per sample
  ascii(36, 'data');
  view.setUint32(40, samples, true);
  bytes.fill(0x80, 44); // 8-bit PCM silence sits at the midpoint
  let binary = '';
  for (const byte of bytes) binary += String.fromCharCode(byte);
  silentUri = `data:audio/wav;base64,${btoa(binary)}`;
  return silentUri;
}

let loop: HTMLAudioElement | null = null;

/**
 * Starts the silent loop. Call it synchronously inside a tap. title names what
 * the lock screen's "now playing" shows while it runs.
 */
export function startKeepAlive(title: string, createAudio = (src: string) => new Audio(src)): void {
  try {
    loop ??= createAudio(silentWavUri());
    loop.loop = true;
    void loop.play()?.catch(() => undefined);
    if (typeof navigator !== 'undefined' && navigator.mediaSession && 'MediaMetadata' in window) {
      navigator.mediaSession.metadata = new MediaMetadata({ title, artist: 'Rennili' });
    }
  } catch {
    // The page still rings while it is on screen.
  }
}

export function stopKeepAlive(): void {
  if (!loop) return;
  loop.pause();
  loop = null;
  try {
    if (typeof navigator !== 'undefined' && navigator.mediaSession) {
      navigator.mediaSession.metadata = null;
    }
  } catch {
    // Nothing to clear.
  }
}

export function keepAliveRunning(): boolean {
  return loop !== null && !loop.paused;
}
