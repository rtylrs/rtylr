import type { DocLanguage } from './languages';

type SiteStrings = {
  siteTitle: string;
  siteDescription: string;
  homeLabel: string;
  mainNavigation: string;
  mobileNavigation: string;
  openNavigation: string;
  closeNavigation: string;
  backToMainMenu: string;
  openSearch: string;
  searchButton: string;
  searchTitle: string;
  closeSearch: string;
  searchPlaceholder: string;
  searchInputLabel: string;
  noSearchResults: string;
  currentLanguage: (name: string) => string;
  sidebarLabel: string;
  breadcrumbs: string;
  breadcrumbHome: string;
  onThisPage: string;
  tagline: string;
  resources: string;
  guide: string;
  guideTitle: string;
  guideIntro: string;
  guideGroup: (moduleName: string) => string;
  englishDocs: string;
  pageNotFound: string;
  backToHome: string;
  modules: Record<string, string>;
};

const STRINGS: Record<DocLanguage, SiteStrings> = {
  en: {
    siteTitle: 'rtylr Docs',
    siteDescription: 'Documentation for the rtylr business operating system.',
    homeLabel: 'rtylr Docs home',
    mainNavigation: 'Main navigation',
    mobileNavigation: 'Mobile navigation',
    openNavigation: 'Toggle navigation bar',
    closeNavigation: 'Close navigation bar',
    backToMainMenu: 'Back to main menu',
    openSearch: 'Open Search',
    searchButton: 'SEARCH',
    searchTitle: 'Search rtylr docs',
    closeSearch: 'Close search',
    searchPlaceholder: 'Search documentation...',
    searchInputLabel: 'Search documentation',
    noSearchResults: 'No documentation matches that search.',
    currentLanguage: (name) => `Language: ${name}`,
    sidebarLabel: 'Docs sidebar',
    breadcrumbs: 'Breadcrumbs',
    breadcrumbHome: 'HOME',
    onThisPage: 'On this page',
    tagline: 'One platform for the work that keeps your business moving.',
    resources: 'Resources',
    guide: 'Guide',
    guideTitle: 'rtylr guide',
    guideIntro: 'What each screen, field and button does, page by page.',
    guideGroup: (moduleName) => `Guide: ${moduleName}`,
    englishDocs: 'Documentation (English)',
    pageNotFound: 'This page could not be found.',
    backToHome: 'Back to home',
    modules: {
      hub: 'Hub',
      flow: 'Work',
      finance: 'Finance',
      hr: 'Human Resources',
      erp: 'Operations',
      crm: 'CRM',
      menu: 'Menu',
      insights: 'Insights',
      recruit: 'Recruit',
      pager: 'Rennili',
    },
  },
  fr: {
    siteTitle: 'Documentation rtylr',
    siteDescription:
      'Apprenez à utiliser rtylr\u00a0: le rôle de chaque écran, de chaque champ et de chaque bouton.',
    homeLabel: 'Accueil de la documentation rtylr',
    mainNavigation: 'Navigation principale',
    mobileNavigation: 'Navigation mobile',
    openNavigation: 'Ouvrir le menu de navigation',
    closeNavigation: 'Fermer le menu de navigation',
    backToMainMenu: 'Retour au menu principal',
    openSearch: 'Ouvrir la recherche',
    searchButton: 'RECHERCHER',
    searchTitle: 'Rechercher dans la documentation',
    closeSearch: 'Fermer la recherche',
    searchPlaceholder: 'Rechercher dans la documentation…',
    searchInputLabel: 'Rechercher dans la documentation',
    noSearchResults: 'Aucun résultat pour cette recherche.',
    currentLanguage: (name) => `Langue\u00a0: ${name}`,
    sidebarLabel: 'Menu de la documentation',
    breadcrumbs: 'Fil d’Ariane',
    breadcrumbHome: 'ACCUEIL',
    onThisPage: 'Sur cette page',
    tagline: 'Une seule plateforme pour gérer votre entreprise au quotidien.',
    resources: 'Ressources',
    guide: 'Guide',
    guideTitle: 'Guide de rtylr',
    guideIntro: 'Le rôle de chaque écran, de chaque champ et de chaque bouton, page par page.',
    guideGroup: (moduleName) => `Guide\u00a0: ${moduleName}`,
    englishDocs: 'Documentation (en anglais)',
    pageNotFound: 'Cette page est introuvable.',
    backToHome: 'Retour à l’accueil',
    modules: {
      hub: 'Accueil',
      flow: 'Work',
      finance: 'Finance',
      hr: 'Ressources humaines',
      erp: 'Opérations',
      crm: 'CRM',
      menu: 'Menu',
      insights: 'Insights',
      recruit: 'Recrutement',
      pager: 'Rennili',
    },
  },
  ar: {
    siteTitle: 'وثائق rtylr',
    siteDescription: 'تعلّم استخدام rtylr: وظيفة كل شاشة وكل حقل وكل زر.',
    homeLabel: 'الصفحة الرئيسية لوثائق rtylr',
    mainNavigation: 'التنقل الرئيسي',
    mobileNavigation: 'التنقل على الهاتف',
    openNavigation: 'فتح قائمة التنقل',
    closeNavigation: 'إغلاق قائمة التنقل',
    backToMainMenu: 'العودة إلى القائمة الرئيسية',
    openSearch: 'فتح البحث',
    searchButton: 'بحث',
    searchTitle: 'البحث في الوثائق',
    closeSearch: 'إغلاق البحث',
    searchPlaceholder: 'ابحث في الوثائق…',
    searchInputLabel: 'البحث في الوثائق',
    noSearchResults: 'لا توجد نتائج لهذا البحث.',
    currentLanguage: (name) => `اللغة: ${name}`,
    sidebarLabel: 'قائمة الوثائق',
    breadcrumbs: 'مسار التنقل',
    breadcrumbHome: 'الرئيسية',
    onThisPage: 'في هذه الصفحة',
    tagline: 'منصة واحدة لإدارة أعمالك يوميًا.',
    resources: 'الموارد',
    guide: 'الدليل',
    guideTitle: 'دليل استخدام rtylr',
    guideIntro: 'وظيفة كل شاشة وكل حقل وكل زر، صفحةً بصفحة.',
    guideGroup: (moduleName) => `الدليل: ${moduleName}`,
    englishDocs: 'الوثائق (بالإنكليزية)',
    pageNotFound: 'هذه الصفحة غير موجودة.',
    backToHome: 'العودة إلى الرئيسية',
    modules: {
      hub: 'الرئيسية',
      flow: 'العمل',
      finance: 'المالية',
      hr: 'الموارد البشرية',
      erp: 'العمليات',
      crm: 'CRM',
      menu: 'القائمة',
      insights: 'التحليلات',
      recruit: 'التوظيف',
      pager: 'رنّيلي',
    },
  },
};

export const strings = (language: DocLanguage): SiteStrings => STRINGS[language];

export function moduleName(language: DocLanguage, module: string): string {
  const name = STRINGS[language].modules[module];
  if (!name) throw new Error(`lib/strings.ts has no ${language} name for the module "${module}"`);
  return name;
}
