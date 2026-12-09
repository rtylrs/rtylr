import { useEffect, useState } from 'react';
import { hasBusinessMismatch, onBusinessMismatch } from '@voxire/api';

interface BusinessMismatchPromptProps {
  onReload?: () => void;
}

export function BusinessMismatchPrompt({ onReload }: BusinessMismatchPromptProps) {
  const [visible, setVisible] = useState(() => hasBusinessMismatch());

  useEffect(() => {
    return onBusinessMismatch(() => {
      setVisible(true);
    });
  }, []);

  if (!visible) return null;

  const handleReload = () => {
    if (onReload) {
      onReload();
      return;
    }
    window.location.reload();
  };

  return (
    <div
      role="alertdialog"
      aria-modal="true"
      aria-labelledby="pos-business-mismatch-title"
      aria-describedby="pos-business-mismatch-description"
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
          id="pos-business-mismatch-title"
          style={{ margin: '0 0 0.75rem', fontSize: '1.125rem', fontWeight: 600 }}
        >
          Active business changed
        </h2>
        <p
          id="pos-business-mismatch-description"
          style={{ margin: '0 0 1.25rem', fontSize: '0.9375rem', lineHeight: 1.5 }}
        >
          Your account switched to a different business in another tab or session. Reload POS before
          continuing so sales and drawer actions go to the right business.
        </p>
        <button
          type="button"
          autoFocus
          onClick={handleReload}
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
          Reload POS
        </button>
      </div>
    </div>
  );
}
