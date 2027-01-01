import type { Tool } from '../types.js';
import { ok, apiErr, found } from '../types.js';

export const listMenuItems: Tool = {
  name: 'pos_list_menu_items',
  description: 'List POS menu items.',
  readOnly: true,
  inputSchema: { type: 'object', properties: {} },
  handler: async (_input, api) => {
    try {
      const res = await api.get('/pos/menu-item/v1/menu-items');
      return ok(res.data);
    } catch (e) {
      return apiErr(e);
    }
  },
};

export const getMenuItem: Tool = {
  name: 'pos_get_menu_item',
  description: 'Get a POS menu item by ID.',
  readOnly: true,
  inputSchema: {
    type: 'object',
    properties: {
      item_id: { type: 'string', description: 'Menu item ID' },
    },
    required: ['item_id'],
  },
  handler: async (input, api) => {
    try {
      const res = await api.get('/pos/menu-item/v1/menu-items');
      return found(res.data?.items, input.item_id, 'Menu item');
    } catch (e) {
      return apiErr(e);
    }
  },
};

export const createMenuItem: Tool = {
  name: 'pos_create_menu_item',
  description: 'Create a new POS menu item.',
  inputSchema: {
    type: 'object',
    properties: {
      name: { type: 'string', description: 'Item name' },
      price: { type: 'string', description: 'Price in smallest currency unit (cents)' },
      category_id: { type: 'string', description: 'Category ID' },
      description: { type: 'string', description: 'Item description' },
      available: { type: 'string', description: 'Whether the item is available ("true" or "false")' },
    },
    required: ['name', 'price'],
  },
  handler: async (input, api) => {
    try {
      const body = { ...input, available: String(input.available) === 'true' };
      const res = await api.post('/pos/menu-items', body);
      return ok(res.data);
    } catch (e) {
      return apiErr(e);
    }
  },
};

export const updateMenuItem: Tool = {
  name: 'pos_update_menu_item',
  description: 'Update a POS menu item.',
  inputSchema: {
    type: 'object',
    properties: {
      item_id: { type: 'string', description: 'Menu item ID' },
      name: { type: 'string', description: 'Item name' },
      price: { type: 'string', description: 'Price in smallest currency unit (cents)' },
      available: { type: 'string', description: 'Whether the item is available ("true" or "false")' },
      description: { type: 'string', description: 'Item description' },
    },
    required: ['item_id'],
  },
  handler: async (input, api) => {
    try {
      const { item_id, ...rest } = input;
      const body = { ...rest, available: String(input.available) === 'true' };
      const res = await api.put(`/pos/menu-items/${encodeURIComponent(String(item_id))}`, body);
      return ok(res.data);
    } catch (e) {
      return apiErr(e);
    }
  },
};

export const toggleMenuItemAvailability: Tool = {
  name: 'pos_toggle_menu_item_availability',
  description: 'Toggle the availability of a POS menu item.',
  inputSchema: {
    type: 'object',
    properties: {
      item_id: { type: 'string', description: 'Menu item ID' },
      available: { type: 'string', description: 'Availability: "true" or "false"' },
    },
    required: ['item_id', 'available'],
  },
  handler: async (input, api) => {
    try {
      const { item_id, available } = input;
      const res = await api.put(`/pos/menu-items/${encodeURIComponent(String(item_id))}/availability`, {
        available: String(available) === 'true',
      });
      return ok(res.data);
    } catch (e) {
      return apiErr(e);
    }
  },
};
