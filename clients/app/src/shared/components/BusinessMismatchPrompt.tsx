import { useEffect, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { hasBusinessMismatch, onBusinessMismatch, startWorkspaceSessionWatcher } from '@voxire/api';
import { clearPreviousPersonTab } from '../services/previousPerson';

interface BusinessMismatchPromptProps {
  onReload?: () => void;
}

const reloadPage = (): void => window.location.reload();

export function BusinessMismatchPrompt({ onReload = reloadPage }: BusinessMismatchPromptProps) {
  const { t } = useTranslation('common');
  const [visible, setVisible] = useState(() => hasBusinessMismatch());

  useEffect(() => {
    const unsubscribe = onBusinessMismatch(() => {
      setVisible(true);
    });
    // Another person's work must not stay on screen until someone presses a button.
    const stopWatcher = startWorkspaceSessionWatcher({
      onPersonChanged: () => {
        clearPreviousPersonTab();
        onReload();
      },
      onSessionBack: () => setVisible(false),
    });
    return () => {
      unsubscribe();
      stopWatcher();
    };
  }, [onReload]);

  if (!visible) return null;

  return (
    <div
      role="alertdialog"
      aria-modal="true"
      aria-labelledby="business-mismatch-title"
      aria-describedby="business-mismatch-description"
      style={{
        position: 'fixed',
        inset: 0,
        zIndex: 99999,
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'center',
        padding: '1.5rem',
        backgroundColor: 'rgba(15, 23, 42, 0.72)',
      }}
    >
      <div
        style={{
          width: '100%',
          maxWidth: '28rem',
          borderRadius: '0.75rem',
          padding: '1.5rem',
          backgroundColor: 'var(--bg-primary, #ffffff)',
          color: 'var(--text-primary, #0f172a)',
          boxShadow: '0 20px 50px rgba(0, 0, 0, 0.35)',
        }}
      >
        <h2
          id="business-mismatch-title"
          style={{ margin: '0 0 0.75rem', fontSize: '1.125rem', fontWeight: 600 }}
        >
          {t('businessMismatch.title', 'Active business changed')}
        </h2>
        <p
          id="business-mismatch-description"
          style={{ margin: '0 0 1.25rem', fontSize: '0.9375rem', lineHeight: 1.5 }}
        >
          {t(
            'businessMismatch.description',
            'Your account switched to a different business in another tab or session. Reload this page before continuing so your changes go to the right business.'
          )}
        </p>
        <button
          type="button"
          autoFocus
          onClick={onReload}
          style={{
            width: '100%',
            padding: '0.625rem 1rem',
            borderRadius: '0.5rem',
            border: 'none',
            backgroundColor: 'var(--accent-primary, #111827)',
            color: '#ffffff',
            fontSize: '0.9375rem',
            fontWeight: 600,
            cursor: 'pointer',
          }}
        >
          {t('businessMismatch.reload', 'Reload page')}
        </button>
      </div>
    </div>
  );
}
