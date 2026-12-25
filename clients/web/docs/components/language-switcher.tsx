'use client';

import { usePathname } from 'next/navigation';
import { useEffect, useRef, useState } from 'react';
import { DOC_LANGUAGES, LANGUAGE_NAMES, pathInLanguage, type DocLanguage } from '../lib/languages';
import { strings } from '../lib/strings';

type LanguageProps = {
  language: DocLanguage;
};

export function LanguageLinks({ language }: LanguageProps) {
  const pathname = usePathname();

  // Plain links: each language has its own root layout, so a switch loads the page anew.
  return (
    <ul className="language-links">
      {DOC_LANGUAGES.map((target) => (
        <li key={target}>
          <a
            href={pathInLanguage(pathname, target)}
            lang={target}
            hrefLang={target}
            onClick={({ currentTarget }) => {
              // Only the browser knows the section; without JavaScript the plain address works.
              currentTarget.href = pathInLanguage(pathname, target, window.location.hash);
            }}
            aria-current={target === language ? 'true' : undefined}
          >
            {LANGUAGE_NAMES[target]}
          </a>
        </li>
      ))}
    </ul>
  );
}

export function LanguageSwitcher({ language }: LanguageProps) {
  const [open, setOpen] = useState(false);
  const container = useRef<HTMLDivElement>(null);
  const button = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    if (!open) return;
    const closeOutside = (event: Event) => {
      if (event.target instanceof Node && !container.current?.contains(event.target))
        setOpen(false);
    };
    const closeOnEscape = (event: KeyboardEvent) => {
      if (event.key !== 'Escape') return;
      setOpen(false);
      button.current?.focus();
    };
    document.addEventListener('pointerdown', closeOutside);
    document.addEventListener('focusin', closeOutside);
    document.addEventListener('keydown', closeOnEscape);
    return () => {
      document.removeEventListener('pointerdown', closeOutside);
      document.removeEventListener('focusin', closeOutside);
      document.removeEventListener('keydown', closeOnEscape);
    };
  }, [open]);

  return (
    <div className="language-switcher" ref={container}>
      <button
        ref={button}
        type="button"
        className="language-switcher__button"
        aria-label={strings(language).currentLanguage(LANGUAGE_NAMES[language])}
        aria-expanded={open}
        onClick={() => setOpen((current) => !current)}
      >
        {LANGUAGE_NAMES[language]} <span aria-hidden="true">⌄</span>
      </button>
      {open && (
        <div className="language-switcher__menu">
          <LanguageLinks language={language} />
        </div>
      )}
    </div>
  );
}
