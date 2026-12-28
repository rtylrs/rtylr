import type { Tool } from '../types.js';
import { ok, apiErr, qs } from '../types.js';

const SUPPLIER_BASE = '/api/erp/supplier/v1/suppliers';

export const listSuppliers: Tool = {
  name: 'erp_list_suppliers',
  description: 'List ERP suppliers.',
  readOnly: true,
  inputSchema: {
    type: 'object',
    properties: {
      page: { type: 'string', description: 'Page number, from 1' },
      page_size: { type: 'string', description: 'Results per page' },
    },
  },
  handler: async (input, api) => {
    try {
      const res = await api.get(`/erp/supplier/v1/suppliers${qs(input, ['page', 'page_size'])}`);
      return ok(res.data);
    } catch (e) {
      return apiErr(e);
    }
  },
};

export const createSupplier: Tool = {
  name: 'erp_create_supplier',
  description: 'Create a new supplier.',
  inputSchema: {
    type: 'object',
    properties: {
      name: { type: 'string', description: 'Supplier name' },
      email: { type: 'string' },
      phone: { type: 'string' },
      address: { type: 'string' },
      notes: { type: 'string' },
    },
    required: ['name'],
  },
  handler: async (input, api) => {
    try {
      const res = await api.post(SUPPLIER_BASE, input);
      return ok(res.data);
    } catch (e) {
      return apiErr(e);
    }
  },
};

export const updateSupplier: Tool = {
  name: 'erp_update_supplier',
  description: 'Update a supplier.',
  inputSchema: {
    type: 'object',
    properties: {
      supplier_id: { type: 'string', description: 'Supplier ID' },
      name: { type: 'string' },
      email: { type: 'string' },
      phone: { type: 'string' },
      address: { type: 'string' },
      notes: { type: 'string' },
    },
    required: ['supplier_id'],
  },
  handler: async (input, api) => {
    try {
      const { supplier_id, ...body } = input;
      const res = await api.put(`${SUPPLIER_BASE}/${encodeURIComponent(String(supplier_id))}`, body);
      return ok(res.data);
    } catch (e) {
      return apiErr(e);
    }
  },
};

export const deleteSupplier: Tool = {
  name: 'erp_delete_supplier',
  description: 'Delete a supplier.',
  inputSchema: {
    type: 'object',
    properties: {
      supplier_id: { type: 'string', description: 'Supplier ID' },
    },
    required: ['supplier_id'],
  },
  handler: async (input, api) => {
    try {
      const res = await api.delete(`${SUPPLIER_BASE}/${encodeURIComponent(String(input.supplier_id))}`);
      return ok(res.data);
    } catch (e) {
      return apiErr(e);
    }
  },
};
