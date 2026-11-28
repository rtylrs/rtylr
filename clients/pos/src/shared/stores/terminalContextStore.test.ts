import { beforeEach, describe, expect, it } from 'vitest';
import { useTerminalContextStore } from './terminalContextStore';

const { getState, setState } = useTerminalContextStore;

beforeEach(() => {
  setState({ businessId: null, locationId: null, terminalId: null });
});

describe('terminalContextStore', () => {
  it('stores selected location and terminal together', () => {
    getState().setTerminalContext(3, 9, '42');

    expect(getState().businessId).toBe('42');
    expect(getState().locationId).toBe(3);
    expect(getState().terminalId).toBe(9);
  });

  it('clears saved location and terminal when switching to another business workspace', () => {
    getState().setTerminalContext(3, 9, '42');

    const switched = getState().syncBusinessContext('99');

    expect(switched).toBe(true);
    expect(getState().businessId).toBe('99');
    expect(getState().locationId).toBeNull();
    expect(getState().terminalId).toBeNull();
  });

  it('keeps saved location and terminal when syncing the same business workspace', () => {
    getState().setTerminalContext(3, 9, '42');

    const switched = getState().syncBusinessContext('42');

    expect(switched).toBe(false);
    expect(getState().locationId).toBe(3);
    expect(getState().terminalId).toBe(9);
  });

  it('clears context when either id is invalid', () => {
    getState().setTerminalContext(0, 9);
    expect(getState().locationId).toBeNull();
    expect(getState().terminalId).toBeNull();

    getState().setTerminalContext(3, Number.NaN);
    expect(getState().locationId).toBeNull();
    expect(getState().terminalId).toBeNull();
  });

  it('rounds valid persisted ids to integers', () => {
    getState().setTerminalContext(3.7, 9.2);

    expect(getState().locationId).toBe(3);
    expect(getState().terminalId).toBe(9);
  });

  it('clears selected location and terminal together', () => {
    getState().setTerminalContext(3, 9);

    getState().clearTerminalContext();

    expect(getState().locationId).toBeNull();
    expect(getState().terminalId).toBeNull();
  });
});
