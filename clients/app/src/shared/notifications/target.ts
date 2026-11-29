import { resolveAppUrl } from '@voxire/config';

export type NotificationTarget = {
  path: string;
  isCurrentOrigin: boolean;
  href: string;
};

/**
 * Where a notification's link leads, if it is safe to follow: a path in this
 * Portal or a page on the dashboard origin. Anything else is ignored.
 */
export function resolveNotificationTarget(
  link: string | undefined,
  originOverride?: string,
  dashOriginOverride?: string
): NotificationTarget | null {
  if (!link) return null;

  try {
    const currentOrigin = originOverride ?? window.location.origin;
    const dashOrigin = dashOriginOverride ?? new URL(resolveAppUrl('dash')).origin;
    const parsed = new URL(link, currentOrigin);
    if (
      (parsed.protocol !== 'http:' && parsed.protocol !== 'https:') ||
      parsed.username ||
      parsed.password ||
      (parsed.origin !== currentOrigin && parsed.origin !== dashOrigin)
    ) {
      return null;
    }

    return {
      path: `${parsed.pathname}${parsed.search}${parsed.hash}`,
      isCurrentOrigin: parsed.origin === currentOrigin,
      href: parsed.toString(),
    };
  } catch {
    return null;
  }
}
