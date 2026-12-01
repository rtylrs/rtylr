import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  keepAliveRunning,
  keepAliveWanted,
  silentWavUri,
  startKeepAlive,
  stopKeepAlive,
} from './keepAlive';

afterEach(() => {
  stopKeepAlive();
  window.localStorage.clear();
});

describe('keepAliveWanted', () => {
  it('stays off until a link turns it on, then remembers it on this phone', () => {
    expect(keepAliveWanted('')).toBe(false);
    expect(keepAliveWanted('?keepalive=1')).toBe(true);
    expect(keepAliveWanted('')).toBe(true);
    expect(keepAliveWanted('?keepalive=0')).toBe(false);
    expect(keepAliveWanted('')).toBe(false);
  });
});

describe('silentWavUri', () => {
  it('is a one second, 8 kHz, 8-bit mono WAV of silence', () => {
    const uri = silentWavUri();
    expect(uri.startsWith('data:audio/wav;base64,')).toBe(true);
    const bytes = Uint8Array.from(atob(uri.split(',')[1]), (c) => c.charCodeAt(0));
    const view = new DataView(bytes.buffer);
    expect(String.fromCharCode(...bytes.slice(0, 4))).toBe('RIFF');
    expect(view.getUint32(24, true)).toBe(8000);
    expect(view.getUint16(34, true)).toBe(8);
    expect(bytes.length).toBe(44 + 8000);
    expect(bytes.slice(44).every((b) => b === 0x80)).toBe(true);
  });
});

describe('startKeepAlive', () => {
  it('loops the silence from the tap and stops it on request', () => {
    const audio = {
      loop: false,
      paused: true,
      play: vi.fn(function (this: { paused: boolean }) {
        this.paused = false;
        return Promise.resolve();
      }),
      pause: vi.fn(function (this: { paused: boolean }) {
        this.paused = true;
      }),
    };
    const create = vi.fn(() => audio as unknown as HTMLAudioElement);

    startKeepAlive('Order 42', create);
    expect(create).toHaveBeenCalledWith(silentWavUri());
    expect(audio.loop).toBe(true);
    expect(keepAliveRunning()).toBe(true);

    // A second tap reuses the same element.
    startKeepAlive('Order 42', create);
    expect(create).toHaveBeenCalledTimes(1);

    stopKeepAlive();
    expect(audio.pause).toHaveBeenCalled();
    expect(keepAliveRunning()).toBe(false);
  });
});
