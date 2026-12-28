import React from 'react';
import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { withScreenOverrides } from '../index';

const generated = Object.freeze({
  list: ({ count }: { count: number }) => <p>{count} records</p>,
  detail: ({ id }: { id: string; back: () => void }) => <p>Record {id}</p>,
  edit: ({ id }: { id: string }) => <p>Edit {id}</p>,
});

describe('withScreenOverrides', () => {
  it('replaces only the selected screen and forwards its typed navigation callback', () => {
    const { list: List, detail: Detail, edit: Edit } = withScreenOverrides(generated, {
      detail: ({ id, back }) => <button onClick={back}>Back from {id}</button>,
    });
    const back = vi.fn();
    render(<><List count={2} /><Detail id="42" back={back} /><Edit id="42" /></>);
    fireEvent.click(screen.getByRole('button', { name: 'Back from 42' }));
    expect(back).toHaveBeenCalledOnce();
    expect(screen.getByText('2 records')).toBeTruthy();
    expect(screen.getByText('Edit 42')).toBeTruthy();
    expect(List).toBe(generated.list);
    expect(Edit).toBe(generated.edit);
    expect(withScreenOverrides(generated, {}).detail).toBe(generated.detail);
  });

  it('does not register extra routes or use inherited or absent overrides', () => {
    const overrides = Object.assign(Object.create({ edit: () => null }), {
      detail: undefined,
      remove: () => null,
    });
    expect(withScreenOverrides(generated, overrides)).toEqual(generated);
  });

  it('checks the generated screen keys and props at compile time', () => {
    withScreenOverrides(generated, {
      // @ts-expect-error A replacement cannot require props the route does not provide.
      detail: ({ id }: { id: number }) => <p>{id}</p>,
    });
    withScreenOverrides(generated, {
      // @ts-expect-error There is no generated delete screen.
      delete: () => null,
    });
  });
});
