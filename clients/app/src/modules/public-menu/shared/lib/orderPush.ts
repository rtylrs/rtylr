import type { PushChannel } from '../../../pager/shared/lib/pushAlerts';
import { menuOrderStatusPath } from '../../menuPaths';

/**
 * Lock-screen pushes for the menu order page. The menu runs on its own origin
 * (tenant subdomains, custom domains), so it needs its own worker:
 * public/menu-order-sw.js. Its scope is the order pages only, which keeps it
 * clear of portal-sw.js at the root.
 */
export function menuOrderPushChannel(hostname?: string): PushChannel {
  return {
    swUrl: '/menu-order-sw.js',
    scope: menuOrderStatusPath('', hostname),
    // Read by public/menu-order-sw.js; keep the two in step.
    textCache: 'menu-order-push-text',
    textPrefix: '/menu-order-push/',
  };
}
