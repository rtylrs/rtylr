import type { Tool } from '../types.js';
import { ok, apiErr, qs } from '../types.js';

export const inventoryReport: Tool = {
  name: 'erp_inventory_report',
  description: 'Get current inventory levels and stock report.',
  readOnly: true,
  inputSchema: {
    type: 'object',
    properties: {
      limit: { type: 'string', description: 'Max results' },
      offset: { type: 'string', description: 'Pagination offset' },
    },
  },
  handler: async (input, api) => {
    try {
      const res = await api.get(`/erp/inventory/v1/report${qs(input, ['limit', 'offset'])}`);
      return ok(res.data);
    } catch (e) {
      return apiErr(e);
    }
  },
};

export const listPriceLists: Tool = {
  name: 'erp_list_price_lists',
  description: 'List ERP price lists.',
  readOnly: true,
  inputSchema: {
    type: 'object',
    properties: {
      limit: { type: 'string', description: 'Max results' },
      offset: { type: 'string', description: 'Pagination offset' },
    },
  },
  handler: async (input, api) => {
    try {
      const res = await api.get(`/erp/price-list/v1/price-lists${qs(input, ['limit', 'offset'])}`);
      return ok(res.data);
    } catch (e) {
      return apiErr(e);
    }
  },
};

export const createPriceList: Tool = {
  name: 'erp_create_price_list',
  description: 'Create a new price list.',
  inputSchema: {
    type: 'object',
    properties: {
      name: { type: 'string', description: 'Price list name' },
      description: { type: 'string' },
      currency: { type: 'string', description: 'ISO currency code' },
    },
    required: ['name'],
  },
  handler: async (input, api) => {
    try {
      const res = await api.post('/api/erp/price-list/v1/price-lists', input);
      return ok(res.data);
    } catch (e) {
      return apiErr(e);
    }
  },
};

export const listStockTransfers: Tool = {
  name: 'erp_list_stock_transfers',
  description: 'List stock transfers between locations.',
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
      const res = await api.get(`/erp/stock-transfer/v1/stock-transfers${qs(input, ['page', 'page_size'])}`);
      return ok(res.data);
    } catch (e) {
      return apiErr(e);
    }
  },
};

export const listStockTakes: Tool = {
  name: 'erp_list_stock_takes',
  description: 'List stock take / physical inventory count sessions.',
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
      const res = await api.get(`/erp/stock-take/v1/stock-takes${qs(input, ['page', 'page_size'])}`);
      return ok(res.data);
    } catch (e) {
      return apiErr(e);
    }
  },
};
