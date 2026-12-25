import type { JSX } from 'react';
import { useTranslation } from 'react-i18next';
import { toast } from 'sonner';
import { GuideMarker } from '@voxire/guide';
import { Switch } from '@voxire/ui';
import { useUserStore } from '../../../../../shared/stores/userStore';
import {
  useGuidePreferences,
  useSaveGuidePreferences,
} from '../../../../../shell/guidePreferences';
import {
  Button,
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from '../../../../../shared/components/ui';

/** Turns the guide markers off or on, and brings back dismissed ones. */
export default function GuideSettings(): JSX.Element {
  const { t } = useTranslation();
  const user = useUserStore((state) => state.user);
  const preferences = useGuidePreferences(user?.id);
  const save = useSaveGuidePreferences(user?.id);
  // Its own mutation, so using the switch does not drop the restore message.
  const restore = useSaveGuidePreferences(user?.id);

  return (
    <Card>
      <CardHeader>
        <div className="flex items-center gap-2">
          <CardTitle>{t('guide.settings.title')}</CardTitle>
          <GuideMarker topic="hub.account.guide-markers" />
        </div>
        <CardDescription>{t('guide.settings.description')}</CardDescription>
      </CardHeader>
      <CardContent className="pt-0 flex flex-col items-start gap-4">
        <div className="flex items-center gap-4">
          <Switch
            id="guide-markers-enabled"
            label={t('guide.settings.enabled')}
            checked={preferences?.enabled ?? false}
            disabled={!preferences}
            onCheckedChange={(enabled) => save.mutate({ enabled })}
          />
          <GuideMarker topic="hub.account.show-guide-markers" />
        </div>
        <div className="flex items-center gap-4">
          <Button
            variant="outline"
            className="h-auto min-h-[44px] shrink whitespace-normal"
            disabled={!preferences?.dismissed.length}
            onClick={() =>
              restore.mutate(
                { restoreAll: true },
                { onSuccess: () => toast.success(t('guide.settings.restored')) }
              )
            }
          >
            {t('guide.settings.restoreAll')}
          </Button>
          <GuideMarker topic="hub.account.restore-guide-markers" />
        </div>
      </CardContent>
    </Card>
  );
}
