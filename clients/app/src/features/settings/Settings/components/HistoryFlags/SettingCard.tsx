import React from 'react';
import { useTranslation } from 'react-i18next';
import { Loader2 } from 'lucide-react';
import type { UseMutationResult, UseQueryResult } from '@tanstack/react-query';
import {
  Button,
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from '../../../../../shared/components/ui';

export const TOUCH = 'min-h-11';
export const DIM = { color: 'var(--dash-text-dim)' };

export interface SettingProps {
  businessId: string;
  canManage: boolean;
}

interface SettingCardProps<T, Input> {
  title: string;
  description: string;
  canManage: boolean;
  query: UseQueryResult<T>;
  save: UseMutationResult<T, Error, Input>;
  changed: boolean;
  onSubmit: () => void;
  onDiscard: () => void;
  children: (saved: T) => React.ReactNode;
}

/** One setting with its own Save, and what it shows while loading or after a failure. */
export function SettingCard<T, Input>({
  title,
  description,
  canManage,
  query,
  save,
  changed,
  onSubmit,
  onDiscard,
  children,
}: SettingCardProps<T, Input>): React.JSX.Element {
  const { t } = useTranslation();
  const idle = !changed || save.isPending;

  const body = (): React.ReactNode => {
    if (query.isPending) {
      return (
        <div className="flex items-center justify-center py-8" role="status">
          <Loader2 size={20} className="animate-spin" aria-hidden />
          <span className="sr-only">{t('settings.historyFlags.loading')}</span>
        </div>
      );
    }
    if (query.isError) {
      return (
        <>
          <p role="alert">{t('settings.historyFlags.loadFailed')}</p>
          <Button
            variant="outline"
            className={`mt-4 ${TOUCH}`}
            onClick={() => void query.refetch()}
          >
            {t('settings.historyFlags.retry')}
          </Button>
        </>
      );
    }
    return (
      <form
        className="space-y-5"
        noValidate
        onSubmit={(event) => {
          event.preventDefault();
          if (!idle) onSubmit();
        }}
      >
        {!canManage ? (
          <p className="text-sm" style={DIM}>
            {t('settings.historyFlags.readOnly')}
          </p>
        ) : null}
        {children(query.data)}
        {canManage ? (
          <div className="flex flex-wrap gap-2">
            <Button type="submit" className={TOUCH} disabled={idle}>
              {save.isPending ? <Loader2 className="animate-spin" aria-hidden /> : null}
              {t('settings.historyFlags.save')}
            </Button>
            <Button
              type="button"
              variant="ghost"
              className={TOUCH}
              disabled={idle}
              onClick={onDiscard}
            >
              {t('settings.historyFlags.discard')}
            </Button>
          </div>
        ) : null}
        {save.isError ? (
          <p role="alert" className="text-sm text-destructive">
            {t('settings.historyFlags.saveFailed')}
          </p>
        ) : null}
        {save.isSuccess ? (
          <p role="status" className="text-sm">
            {t('settings.historyFlags.saved')}
          </p>
        ) : null}
      </form>
    );
  };

  return (
    <Card role="group" aria-label={title}>
      <CardHeader>
        <CardTitle>{title}</CardTitle>
        <CardDescription>{description}</CardDescription>
      </CardHeader>
      <CardContent>{body()}</CardContent>
    </Card>
  );
}
