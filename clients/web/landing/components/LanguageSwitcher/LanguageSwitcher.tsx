import React, { useState, useCallback, useEffect } from 'react';
import Link from 'next/link';
import { useRouter } from 'next/router';
import { Check, ChevronDown, Globe } from 'lucide-react';
import { useTranslation } from 'react-i18next';
import { cn } from '../../lib/cn';
import { useLanguageHref } from '../../hooks/useLanguageHref';
import { shippedLocales, localeFromPath } from '../../lib/locales';
import styles from './LanguageSwitcher.module.scss';

/**
 * Endonyms are shown as-is, never translated (that is the whole point of
 * an endonym: "العربية" reads as itself in every locale). Hidden entirely
 * while fewer than two locales are shipped - see the `shipped` flag's
 * contract in lib/locales.ts. A route with no translation in the target
 * locale falls back to that locale's home page rather than linking to a
 * page that does not exist there.
 */
interface LanguageSwitcherProps {
  /** Opens the panel above the trigger instead of below. Use this wherever
   *  the trigger sits near the bottom of its container - the mobile menu
   *  footer, for instance - so the panel doesn't render off-screen. */
  openUpward?: boolean;
}

export const LanguageSwitcher: React.FC<LanguageSwitcherProps> = ({ openUpward = false }) => {
  const { t } = useTranslation();
  const router = useRouter();
  const [open, setOpen] = useState(false);
  const trigger = React.useRef<HTMLButtonElement>(null);
  const panelId = React.useId();
  const locales = shippedLocales();
  const current = localeFromPath(router.asPath);
  const targetHref = useLanguageHref();

  useEffect(() => {
    if (!open) return undefined;

    const handleClickOutside = (event: MouseEvent) => {
      const target = event.target as Element;
      if (!target.closest('.language-switcher-container')) setOpen(false);
    };
    const handleEscape = (event: KeyboardEvent) => {
      if (event.key === 'Escape') {
        // Close this disclosure before the enclosing mobile navigation.
        event.stopPropagation();
        setOpen(false);
        trigger.current?.focus();
      }
    };

    document.addEventListener('mousedown', handleClickOutside);
    document.addEventListener('keydown', handleEscape, true);
    return () => {
      document.removeEventListener('mousedown', handleClickOutside);
      document.removeEventListener('keydown', handleEscape, true);
    };
  }, [open]);

  const toggle = useCallback(() => setOpen((prev) => !prev), []);

  if (locales.length < 2) return null;

  return (
    <div className={cn(styles.container, 'language-switcher-container')}>
      <button
        ref={trigger}
        data-language-trigger=""
        type="button"
        className={styles.trigger}
        onClick={toggle}
        aria-expanded={open}
        aria-controls={open ? panelId : undefined}
        aria-label={`${t('common.a11y.languageSwitcher')}: ${current.endonym}`}
      >
        <Globe size={16} strokeWidth={1.7} aria-hidden />
        <bdi>{current.code.toUpperCase()}</bdi>
        <ChevronDown className={styles.icon} size={14} aria-hidden />
      </button>
      {open && (
        <div id={panelId} className={cn(styles.panel, openUpward && styles.panelUp)}>
          {locales.map((l) => (
            <Link
              key={l.code}
              href={targetHref(l.code)}
              lang={l.htmlLang}
              className={styles.option}
              aria-current={l.code === current.code ? 'true' : undefined}
              onClick={() => setOpen(false)}
            >
              <bdi>{l.endonym}</bdi>
              {l.code === current.code && <Check size={16} aria-hidden />}
            </Link>
          ))}
        </div>
      )}
    </div>
  );
};

export default LanguageSwitcher;
