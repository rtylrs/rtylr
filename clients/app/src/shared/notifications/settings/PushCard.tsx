import { GuideBeside } from '../../components/GuideBeside';
import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { toast } from 'sonner';
import {
  Button,
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from '../../components/ui';
import { usePushConfig } from '../../hooks/queries/useNotificationPreferences';
import { currentPushState, disablePush, enablePush, type PushState } from '../push';

/**
 * Turns banners on or off for the browser in front of the person. Hidden
 * until the server can send pushes.
 */
export function PushCard() {
  const { t } = useTranslation();
  const { data: config } = usePushConfig();
  const [state, setState] = useState<PushState | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    if (!config?.enabled) return;
    let live = true;
    currentPushState()
      .then((next) => live && setState(next))
      .catch(() => live && setState('unsupported'));
    return () => {
      live = false;
    };
  }, [config?.enabled]);

  if (!config?.enabled || state === null) return null;

  const toggle = async () => {
    setBusy(true);
    try {
      const next = state === 'on' ? await disablePush() : await enablePush(config.publicKey);
      setState(next);
    } catch {
      toast.error(t('notifications.settings.push.failed'));
      setState(await currentPushState().catch(() => 'off' as const));
    } finally {
      setBusy(false);
    }
  };

  const canToggle = state === 'on' || state === 'off';
  const message =
    state === 'blocked'
      ? t('notifications.settings.push.blocked')
      : state === 'ios-tab'
        ? t('notifications.settings.push.iosTab')
        : state === 'unsupported'
          ? t('notifications.settings.push.unsupported')
          : null;

  return (
    <Card>
      <CardHeader>
        <GuideBeside guide="hub.notification-settings.push">
          <CardTitle>{t('notifications.settings.push.title')}</CardTitle>
        </GuideBeside>
        <CardDescription>{t('notifications.settings.push.description')}</CardDescription>
      </CardHeader>
      <CardContent className="pt-0">
        {canToggle ? (
          <div className="notif-setting-row">
            <span className="notif-grid-label" role="status">
              {state === 'on'
                ? t('notifications.settings.push.on')
                : t('notifications.settings.push.off')}
            </span>
            <Button
              variant={state === 'on' ? 'outline' : 'default'}
              size="sm"
              disabled={busy}
              onClick={() => void toggle()}
            >
              {state === 'on'
                ? t('notifications.settings.push.turnOff')
                : t('notifications.settings.push.turnOn')}
            </Button>
          </div>
        ) : (
          <p className="notif-grid-desc" role="note">
            {message}
          </p>
        )}
      </CardContent>
    </Card>
  );
}
