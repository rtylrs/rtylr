const labels = {
  en: {
    page: 'About', story: 'Our Story', info: 'Info', hours: 'Hours', address: 'Address',
    phone: 'Phone', email: 'Email', website: 'Website', follow: 'Follow Us',
    empty: "Business details haven't been added yet.",
  },
  ar: {
    page: 'من نحن', story: 'قصتنا', info: 'معلومات', hours: 'ساعات العمل', address: 'العنوان',
    phone: 'الهاتف', email: 'البريد الإلكتروني', website: 'الموقع الإلكتروني', follow: 'تابعونا',
    empty: 'لم تُضف معلومات النشاط بعد.',
  },
  fr: {
    page: 'À propos', story: 'Notre histoire', info: 'Informations', hours: 'Horaires', address: 'Adresse',
    phone: 'Téléphone', email: 'E-mail', website: 'Site web', follow: 'Suivez-nous',
    empty: 'Les informations de l’établissement ne sont pas encore disponibles.',
  },
};

export function aboutLabels(language?: string) {
  return language === 'ar' || language === 'fr' ? labels[language] : labels.en;
}
