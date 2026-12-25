import React from 'react';
import { DropdownMenuItem } from '@voxire/ui';
import { STATUS_COLORS } from '../../features/projects/statusUtils';

/**
 * A row of preset colours to pick one from, as status and label editors show
 * it. The chosen swatch gets a ring; each swatch names its colour for screen
 * readers through `labelFor`. Inside a dropdown menu pass `menu`, so the
 * swatches are menu items the arrow keys reach and choosing one keeps the menu
 * open. `touch` makes each button a 44px target on a phone with the colour drawn
 * inside it, so neighbours never share a pixel and a minimum button height
 * cannot stretch the circle, in rows of four. From `md` up it looks like `md`.
 */
const ColorSwatchRow = ({
  value,
  onChange,
  labelFor,
  colors = STATUS_COLORS,
  size = 'md',
  disabled = false,
  menu = false,
  className = '',
}: {
  value: string;
  onChange: (color: string) => void;
  labelFor: (color: string) => string;
  colors?: readonly string[];
  size?: 'sm' | 'md' | 'touch';
  disabled?: boolean;
  menu?: boolean;
  className?: string;
}): React.JSX.Element => (
  <div
    className={`flex flex-wrap items-center ${size === 'touch' ? 'max-w-44 md:max-w-none md:gap-1.5' : 'gap-1.5'} ${className}`}
  >
    {colors.map((c) => {
      const chosen = value.toLowerCase() === c.toLowerCase();
      const paint = {
        backgroundColor: c,
        outline: chosen ? `2px solid ${c}` : 'none',
        outlineOffset: 2,
      };
      const look =
        size === 'touch'
          ? {
              className:
                'flow-focus flex h-11 w-11 shrink-0 items-center justify-center rounded-full p-0 disabled:opacity-40 md:h-5 md:w-5',
              children: (
                <span
                  aria-hidden="true"
                  className="h-8 w-8 shrink-0 rounded-full md:h-5 md:w-5"
                  style={paint}
                />
              ),
            }
          : {
              className: `flow-focus shrink-0 rounded-full p-0 disabled:opacity-40 ${size === 'sm' ? 'h-4 w-4' : 'h-5 w-5'}`,
              style: paint,
            };
      return menu ? (
        <DropdownMenuItem
          key={c}
          role="menuitemradio"
          aria-checked={chosen}
          aria-label={labelFor(c)}
          disabled={disabled}
          onSelect={(event) => {
            event.preventDefault();
            onChange(c);
          }}
          {...look}
        />
      ) : (
        <button
          key={c}
          type="button"
          disabled={disabled}
          onClick={() => onChange(c)}
          aria-label={labelFor(c)}
          aria-pressed={chosen}
          {...look}
        />
      );
    })}
  </div>
);

export default ColorSwatchRow;
