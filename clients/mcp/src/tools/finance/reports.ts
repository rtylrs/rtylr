import type { Tool } from '../types.js';
import { ok, apiErr, qs } from '../types.js';

const PERIOD_ENUM = ['month', 'quarter', 'year'];

export const profitLoss: Tool = {
  name: 'finance_profit_loss',
  description: 'Get the profit & loss report for the month, quarter or year containing a date.',
  readOnly: true,
  inputSchema: {
    type: 'object',
    properties: {
      period: { type: 'string', description: 'Length of the reporting period', enum: PERIOD_ENUM },
      date: { type: 'string', description: 'Any date inside the period (YYYY-MM-DD)' },
    },
    required: ['period', 'date'],
  },
  handler: async (input, api) => {
    try {
      const res = await api.get(`/finance/report/v1/pl${qs(input, ['period', 'date'])}`);
      return ok(res.data);
    } catch (e) {
      return apiErr(e);
    }
  },
};

export const balanceSheet: Tool = {
  name: 'finance_balance_sheet',
  description: 'Get balance sheet as of a given date.',
  readOnly: true,
  inputSchema: {
    type: 'object',
    properties: {
      as_of: { type: 'string', description: 'Balance date, today if left out (YYYY-MM-DD)' },
    },
  },
  handler: async (input, api) => {
    try {
      const res = await api.get(`/finance/statement/v1/balance-sheet${qs(input, ['as_of'])}`);
      return ok(res.data);
    } catch (e) {
      return apiErr(e);
    }
  },
};

export const cashFlow: Tool = {
  name: 'finance_cash_flow',
  description: 'Get the cash flow statement for the current month, quarter or year.',
  readOnly: true,
  inputSchema: {
    type: 'object',
    properties: {
      period: { type: 'string', description: 'Current period to report on', enum: PERIOD_ENUM },
    },
    required: ['period'],
  },
  handler: async (input, api) => {
    try {
      const res = await api.get(`/finance/statement/v1/cash-flow${qs(input, ['period'])}`);
      return ok(res.data);
    } catch (e) {
      return apiErr(e);
    }
  },
};

export const taxConfig: Tool = {
  name: 'finance_tax_config',
  description: 'Get tax configuration (rates and rules).',
  readOnly: true,
  inputSchema: { type: 'object', properties: {} },
  handler: async (_input, api) => {
    try {
      const res = await api.get('/finance/report/v1/tax-config');
      return ok(res.data);
    } catch (e) {
      return apiErr(e);
    }
  },
};

export const chartOfAccounts: Tool = {
  name: 'finance_chart_of_accounts',
  description: 'Get the chart of accounts (hierarchical tree).',
  readOnly: true,
  inputSchema: { type: 'object', properties: {} },
  handler: async (_input, api) => {
    try {
      const res = await api.get('/finance/account/v1/chart-of-accounts');
      return ok(res.data);
    } catch (e) {
      return apiErr(e);
    }
  },
};

export const listJournalEntries: Tool = {
  name: 'finance_list_journal_entries',
  description: 'List journal entries.',
  readOnly: true,
  inputSchema: {
    type: 'object',
    properties: {
      from_date: { type: 'string', description: 'Start date (YYYY-MM-DD)' },
      to_date: { type: 'string', description: 'End date (YYYY-MM-DD)' },
      page: { type: 'string', description: 'Page number, from 1' },
      limit: { type: 'string', description: 'Results per page' },
    },
  },
  handler: async (input, api) => {
    try {
      const res = await api.get(`/finance/journal/v1/entries${qs(input, ['from_date', 'to_date', 'page', 'limit'])}`);
      return ok(res.data);
    } catch (e) {
      return apiErr(e);
    }
  },
};

export const postJournalEntry: Tool = {
  name: 'finance_post_journal_entry',
  description: 'Post a draft journal entry (moves it to posted status).',
  inputSchema: {
    type: 'object',
    properties: {
      entry_id: { type: 'string', description: 'Journal entry ID' },
    },
    required: ['entry_id'],
  },
  handler: async (input, api) => {
    try {
      const res = await api.post(`/finance/journal/${encodeURIComponent(String(input.entry_id))}/post`, {});
      return ok(res.data);
    } catch (e) {
      return apiErr(e);
    }
  },
};
