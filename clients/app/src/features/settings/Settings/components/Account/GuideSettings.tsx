import type { JSX } from 'react';
import { useTranslation } from 'react-i18next';
import { toast } from 'sonner';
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
        <CardTitle>{t('guide.settings.title')}</CardTitle>
        <CardDescription>{t('guide.settings.description')}</CardDescription>
      </CardHeader>
      <CardContent className="pt-0 flex flex-col items-start gap-4">
        <Switch
          id="guide-markers-enabled"
          label={t('guide.settings.enabled')}
          checked={preferences?.enabled ?? false}
          disabled={!preferences}
          onCheckedChange={(enabled) => save.mutate({ enabled })}
        />
        <Button
          variant="outline"
          className="min-h-[44px]"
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
      </CardContent>
    </Card>
  );
}
