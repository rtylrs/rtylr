import { describe, expect, it } from 'vitest';
import { getDeviceDetails } from './deviceDetails';

describe('getDeviceDetails', () => {
  it.each([
    [
      'Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Mobile Safari/537.36',
      { kind: 'mobile', browser: 'Chrome', platform: 'Android' },
    ],
    [
      'Mozilla/5.0 (Linux; Android 13; SM-X200) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36',
      { kind: 'tablet', browser: 'Chrome', platform: 'Android' },
    ],
    [
      'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36 Edg/126.0.0.0',
      { kind: 'desktop', browser: 'Edge', platform: 'Windows' },
    ],
    ['', { kind: 'unknown', browser: '', platform: '' }],
  ])('reads %s', (userAgent, details) => {
    expect(getDeviceDetails(userAgent)).toEqual(details);
  });
});
