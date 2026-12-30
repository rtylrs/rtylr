import { Laptop, Monitor, Smartphone, Tablet } from 'lucide-react';

type DeviceKind = 'mobile' | 'tablet' | 'desktop' | 'unknown';

/**
 * Facts about a device, not display text.
 *
 * This used to return a ready-made `label` and `description`, which meant a
 * module-level function was composing user-facing English: "Chrome on macOS"
 * glued with the word "on", `kind` capitalised into "Mobile", and literals for
 * "Unknown device" and "Device information unavailable" (rtylr#1266).
 *
 * `t` cannot be reached from here, and threading it in would only move the
 * problem. So the function reports what it detected and the component formats
 * it. Browser and platform names stay literal: they are proper nouns and are
 * the same in every language.
 */
export interface DeviceDetails {
  kind: DeviceKind;
  /** A proper noun, or empty when the user agent said nothing useful. */
  browser: string;
  /** A proper noun, or empty when undetected. */
  platform: string;
}

export function getDeviceDetails(userAgent: string): DeviceDetails {
  const ua = userAgent.toLowerCase();
  if (!ua) {
    return { kind: 'unknown', browser: '', platform: '' };
  }

  const isTablet =
    /ipad|tablet|playbook|silk/.test(ua) ||
    (/android/.test(ua) && !/mobile|android tv|googletv|smart-tv|tv/.test(ua));
  const kind: DeviceKind = isTablet
    ? 'tablet'
    : /iphone|android.*mobile|mobile/.test(ua)
      ? 'mobile'
      : /android tv|googletv|smart-tv|tv/.test(ua)
        ? 'unknown'
        : 'desktop';

  const browser = /edg\//.test(ua)
    ? 'Edge'
    : /opr\//.test(ua)
      ? 'Opera'
      : /electron/.test(ua)
        ? 'Electron'
        : /firefox|fxios/.test(ua)
          ? 'Firefox'
          : /chrome|crios/.test(ua)
            ? 'Chrome'
            : /safari/.test(ua)
              ? 'Safari'
              : '';

  const platform = /iphone/.test(ua)
    ? 'iPhone'
    : /ipad/.test(ua)
      ? 'iPad'
      : /android/.test(ua)
        ? 'Android'
        : /mac os|macintosh/.test(ua)
          ? 'macOS'
          : /windows/.test(ua)
            ? 'Windows'
            : /linux/.test(ua)
              ? 'Linux'
              : '';

  return { kind, browser, platform };
}

export function getDeviceIcon(kind: DeviceKind) {
  switch (kind) {
    case 'mobile':
      return Smartphone;
    case 'tablet':
      return Tablet;
    case 'desktop':
      return Laptop;
    default:
      return Monitor;
  }
}
