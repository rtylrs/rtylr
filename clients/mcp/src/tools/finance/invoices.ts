import type { Tool } from '../types.js';
import { ok, apiErr, qs } from '../types.js';

const STATUS_ENUM = ['draft', 'sent', 'paid', 'overdue', 'cancelled'];

export const listInvoices: Tool = {
  name: 'finance_list_invoices',
  description: 'List finance invoices. Supports search and filtering by status, customer and date.',
  readOnly: true,
  inputSchema: {
    type: 'object',
    properties: {
      status: { type: 'string', description: 'Filter by status' },
      search: { type: 'string', description: 'Search invoices' },
      customer_id: { type: 'string', description: 'Filter by customer ID' },
      date_from: { type: 'string', description: 'Start date (YYYY-MM-DD)' },
      date_to: { type: 'string', description: 'End date (YYYY-MM-DD)' },
      page: { type: 'string', description: 'Page number, from 1' },
      page_size: { type: 'string', description: 'Results per page' },
    },
  },
  handler: async (input, api) => {
    try {
      const res = await api.get(`/finance/invoices/v1/invoices${qs(input, ['status', 'search', 'customer_id', 'date_from', 'date_to', 'page', 'page_size'])}`);
      return ok(res.data);
    } catch (e) {
      return apiErr(e);
    }
  },
};

export const getInvoice: Tool = {
  name: 'finance_get_invoice',
  description: 'Get a single invoice by ID.',
  readOnly: true,
  inputSchema: {
    type: 'object',
    properties: {
      invoice_id: { type: 'string', description: 'Invoice ID' },
    },
    required: ['invoice_id'],
  },
  handler: async (input, api) => {
    try {
      const res = await api.get(`/finance/invoices/v1/invoices/${encodeURIComponent(String(input.invoice_id))}`);
      return ok(res.data);
    } catch (e) {
      return apiErr(e);
    }
  },
};

export const createInvoice: Tool = {
  name: 'finance_create_invoice',
  description: 'Create a new invoice.',
  inputSchema: {
    type: 'object',
    properties: {
      customer_id: { type: 'string', description: 'Customer ID' },
      amount: { type: 'string', description: 'Total amount in smallest currency unit' },
      currency: { type: 'string', description: 'ISO currency code e.g. USD' },
      due_date: { type: 'string', description: 'ISO 8601 date' },
      notes: { type: 'string' },
    },
    required: ['customer_id', 'amount'],
  },
  handler: async (input, api) => {
    try {
      const res = await api.post('/finance/invoices', input);
      return ok(res.data);
    } catch (e) {
      return apiErr(e);
    }
  },
};

export const updateInvoice: Tool = {
  name: 'finance_update_invoice',
  description: 'Update an invoice.',
  inputSchema: {
    type: 'object',
    properties: {
      invoice_id: { type: 'string', description: 'Invoice ID' },
      status: { type: 'string', enum: STATUS_ENUM },
      due_date: { type: 'string' },
      notes: { type: 'string' },
    },
    required: ['invoice_id'],
  },
  handler: async (input, api) => {
    try {
      const { invoice_id, ...body } = input;
      const res = await api.put(`/finance/invoices/${encodeURIComponent(String(invoice_id))}`, body);
      return ok(res.data);
    } catch (e) {
      return apiErr(e);
    }
  },
};

export const deleteInvoice: Tool = {
  name: 'finance_delete_invoice',
  description: 'Delete an invoice (only possible while in draft status).',
  inputSchema: {
    type: 'object',
    properties: {
      invoice_id: { type: 'string', description: 'Invoice ID' },
    },
    required: ['invoice_id'],
  },
  handler: async (input, api) => {
    try {
      const res = await api.delete(`/finance/invoices/${encodeURIComponent(String(input.invoice_id))}`);
      return ok(res.data);
    } catch (e) {
      return apiErr(e);
    }
  },
};
