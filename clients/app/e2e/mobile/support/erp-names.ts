import { ERP_LONG_PRODUCT_ID, erpProducts } from './erp';
import type { MobileLanguage } from './session';

export const LONG_LATIN = 'Single origin Ethiopian Yirgacheffe whole bean coffee, 1 kilo';
export const LONG_ARABIC = 'قهوة إثيوبية يرغاتشيف أحادية المصدر حبوب كاملة محمصة تحميصًا فاتحًا';

/** The products of the workspace with one very long Latin name and one very long Arabic name. */
export const erpLongNames = (language: MobileLanguage) =>
  erpProducts(language).map((product) => {
    if (product.id === ERP_LONG_PRODUCT_ID) return { ...product, name: LONG_LATIN };
    if (product.id === '6187') return { ...product, name: LONG_ARABIC };
    return product;
  });
