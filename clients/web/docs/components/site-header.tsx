'use client';

import Link from 'next/link';
import { usePathname } from 'next/navigation';
import { useEffect, useMemo, useState } from 'react';
import type { SearchEntry } from '../lib/content';
import { localPath, type DocLanguage } from '../lib/languages';
import { strings } from '../lib/strings';
import { LanguageLinks, LanguageSwitcher } from './language-switcher';
import type { NavGroup } from './navigation-data';

type SiteHeaderProps = {
  language: DocLanguage;
  navGroups: NavGroup[];
  searchEntries: SearchEntry[];
};

export function SiteHeader({ language, navGroups, searchEntries }: SiteHeaderProps) {
  const text = strings(language);
  const home = localPath(language, '/');
  const pathname = usePathname();
  const [openMenu, setOpenMenu] = useState<string | null>(null);
  const [mobileOpen, setMobileOpen] = useState(false);
  const [searchOpen, setSearchOpen] = useState(false);
  const [query, setQuery] = useState('');

  useEffect(() => {
    setOpenMenu(null);
    setMobileOpen(false);
  }, [pathname]);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === '/' && document.activeElement?.tagName !== 'INPUT') {
        event.preventDefault();
        setSearchOpen(true);
      }
      if (event.key === 'Escape') {
        setSearchOpen(false);
        setMobileOpen(false);
        setOpenMenu(null);
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, []);

  const results = useMemo(() => {
    const needle = query.trim().toLowerCase().replace(/[-_]/g, ' ');
    if (!needle) return searchEntries.slice(0, 8);
    return searchEntries
      .filter((entry) => `${entry.title} ${entry.description}`.toLowerCase().replace(/[-_]/g, ' ').includes(needle))
      .slice(0, 8);
  }, [query, searchEntries]);

  const toggleMenu = (label: string) => {
    setOpenMenu((current) => (current === label ? null : label));
  };

  return (
    <>
      <header className="site-header">
        <div className="site-header__inner">
          <button
            className="mobile-menu-button"
            aria-label={text.openNavigation}
            aria-expanded={mobileOpen}
            onClick={() => setMobileOpen(true)}
          >
            <span aria-hidden="true">☰</span>
          </button>

          <Link href={home} className="site-logo" aria-label={text.homeLabel}>
            <img src="/logo-light.png" alt="rtylr" />
          </Link>

          <nav className="desktop-nav" aria-label={text.mainNavigation}>
            {navGroups.map((group) => (
              <div className="nav-group" key={group.label}>
                <button
                  className="nav-group__button"
                  aria-expanded={openMenu === group.label}
                  onClick={() => toggleMenu(group.label)}
                >
                  {group.label} <span aria-hidden="true">⌄</span>
                </button>
                {openMenu === group.label && (
                  <div className="nav-dropdown">
                    <div className="nav-dropdown__eyebrow">{group.label}</div>
                    <div className="nav-dropdown__items">
                      {group.items.map((item) => (
                        <Link href={item.href} lang={item.lang} key={`${group.label}-${item.label}`} onClick={() => setOpenMenu(null)}>
                          <span>{item.label}</span>
                          {item.detail && <small>{item.detail}</small>}
                        </Link>
                      ))}
                    </div>
                  </div>
                )}
              </div>
            ))}
          </nav>

          <div className="site-header__actions">
            {language === 'en' && (
              <Link className="get-started-link" href="/getting-started/introduction">
                Get started <span aria-hidden="true">⌄</span>
              </Link>
            )}
            <LanguageSwitcher language={language} />
            <button className="theme-button" aria-label={text.toggleTheme}>
              ◐
            </button>
            <button className="search-button" aria-label={text.openSearch} onClick={() => setSearchOpen(true)}>
              <span aria-hidden="true">⌕</span> {text.searchButton} <kbd>/</kbd>
            </button>
          </div>

          <button
            className="mobile-search-button"
            aria-label={text.openSearch}
            onClick={() => setSearchOpen(true)}
          >
            ⌕ <span>{text.searchButton}</span> <kbd>/</kbd>
          </button>
        </div>

        {mobileOpen && (
          <div className="mobile-drawer" role="dialog" aria-label={text.mobileNavigation}>
            <div className="mobile-drawer__top">
              <Link href={home} className="site-logo" aria-label={text.homeLabel}>
                <img src="/logo-light.png" alt="rtylr" />
              </Link>
              <div className="mobile-drawer__actions">
                <button className="theme-button" aria-label={text.toggleTheme}>◔</button>
                <button className="drawer-close" aria-label={text.closeNavigation} onClick={() => setMobileOpen(false)}>
                  ×
                </button>
              </div>
            </div>
            <nav aria-label={text.mobileNavigation}>
              {navGroups.map((group) => (
                <div className="mobile-nav-group" key={group.label}>
                  <button onClick={() => toggleMenu(group.label)} aria-expanded={openMenu === group.label}>
                    {group.label} <span aria-hidden="true">⌄</span>
                  </button>
                  {openMenu === group.label && (
                    <div className="mobile-nav-submenu">
                      <button className="mobile-back" onClick={() => setOpenMenu(null)}>
                        <span><span className="direction-arrow" aria-hidden="true">←</span> {text.backToMainMenu}</span>
                      </button>
                      {group.items.map((item) => (
                        <Link href={item.href} lang={item.lang} key={`${group.label}-${item.label}`}>
                          {item.label}
                        </Link>
                      ))}
                    </div>
                  )}
                </div>
              ))}
            </nav>
            <LanguageLinks language={language} />
          </div>
        )}
      </header>

      {searchOpen && (
        <div className="search-overlay" role="dialog" aria-modal="true" aria-label={text.searchTitle}>
          <button className="search-overlay__backdrop" aria-label={text.closeSearch} onClick={() => setSearchOpen(false)} />
          <div className="search-panel">
            <div className="search-panel__top">
              <span>{text.searchTitle}</span>
              <button onClick={() => setSearchOpen(false)} aria-label={text.closeSearch}>×</button>
            </div>
            <input
              autoFocus
              value={query}
              onChange={(event) => setQuery(event.target.value)}
              placeholder={text.searchPlaceholder}
              aria-label={text.searchInputLabel}
            />
            <div className="search-results">
              {results.map((entry) => (
                <Link href={entry.route} key={entry.route} onClick={() => setSearchOpen(false)}>
                  <strong>{entry.title}</strong>
                  <span>{entry.description}</span>
                </Link>
              ))}
              {!results.length && <p className="search-empty">{text.noSearchResults}</p>}
            </div>
          </div>
        </div>
      )}
    </>
  );
}
