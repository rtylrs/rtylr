import { useId } from 'react';
import { useTranslation } from 'react-i18next';
import { Check, ChevronDown } from 'lucide-react';
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from '@voxire/ui';
import { selectLanguage } from '../shared/services/i18next';

const languages = [
  { code: 'en', label: 'English' },
  { code: 'fr', label: 'Français' },
  { code: 'ar', label: 'العربية' },
] as const;

export default function LanguagePicker() {
  const { t, i18n } = useTranslation();
  const languageLabelId = useId();
  const language = i18n.language.split('-')[0];
  const selectedLanguage = languages.find(({ code }) => code === language) ?? languages[0];
  return (
    <div className="portal-language">
      <span id={languageLabelId}>{t('common.nav.language')}</span>
      <DropdownMenu modal={false} dir={i18n.dir()}>
        <DropdownMenuTrigger asChild>
          <button
            type="button"
            className="portal-language-trigger"
            aria-labelledby={`${languageLabelId} ${languageLabelId}-value`}
          >
            <span id={`${languageLabelId}-value`} lang={selectedLanguage.code} dir="auto">
              {selectedLanguage.label}
            </span>
            <ChevronDown size={14} aria-hidden="true" />
          </button>
        </DropdownMenuTrigger>
        <DropdownMenuContent
          data-portal-profile-menu
          aria-labelledby={languageLabelId}
          align="end"
          side="top"
          sideOffset={6}
          collisionPadding={12}
          className="portal-language-menu z-[70] min-w-[148px]"
        >
          {languages.map(({ code, label }) => (
            <DropdownMenuItem
              key={code}
              role="menuitemradio"
              aria-checked={language === code}
              className="portal-language-option"
              onSelect={() => selectLanguage(code)}
            >
              <span lang={code} dir="auto">
                {label}
              </span>
              {language === code && <Check size={14} aria-hidden="true" />}
            </DropdownMenuItem>
          ))}
        </DropdownMenuContent>
      </DropdownMenu>
    </div>
  );
}
