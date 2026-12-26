import React from 'react';
import {createRoot} from 'react-dom/client';
import './src/globals.css';
import {initTestI18n,switchLanguage} from './src/test/i18n';
import MovementTotals from './src/features/close-session/MovementTotals';
const lang=location.search.slice(1) as 'en'|'ar'|'fr';
await initTestI18n();
await switchLanguage(lang);
document.documentElement.dir=lang==='ar'?'rtl':'ltr';
const rows=[
 ['KWD','expense','cash','1.235'],
 ['LBP','swap_in','cash','180000.000'],
 ['USD','customer_payment','card','12.500'],
 ['USD','drop','cash','20.000'],
 ['USD','expense','cash','3.500'],
 ['USD','supplier_payment','cash','1234567.890'],
 ['USD','swap_out','cash','2.000'],
 ['USD','top_up','cash','25.000'],
].map(([currency,kind,paymentMethod,amount])=>({currency,kind,paymentMethod,amount}));
createRoot(document.getElementById('root')!).render(<main className="p-4 bg-pos-bg min-h-screen"><MovementTotals rows={rows}/></main>);
