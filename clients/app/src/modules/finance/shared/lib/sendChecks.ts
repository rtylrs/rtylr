import type { Invoice } from '../services/financeApi';
import { incompleteLines, type IncompleteLine } from './incompleteLines';

/** Whether there is an address to email. One made of spaces is none. */
export const hasEmail = (email: string | null | undefined): boolean => Boolean(email?.trim());

/** The lines to ask about before an invoice is sent: only a draft's. */
export const linesToAskAbout = (invoice: Invoice): IncompleteLine[] =>
  invoice.status === 'Draft' ? incompleteLines(invoice.items) : [];
