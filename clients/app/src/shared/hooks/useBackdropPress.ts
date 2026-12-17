import { useRef, type MouseEvent } from 'react';

interface BackdropPressHandlers {
  onMouseDown: (event: MouseEvent) => void;
  onMouseUp: (event: MouseEvent) => void;
  onClick: () => void;
}

/**
 * Handlers for a dialog's backdrop that react only to a press that starts and
 * ends on the backdrop itself. A click alone is not enough: after a text
 * selection that is let go outside the panel, the browser sends the click to
 * the backdrop as well.
 */
export function useBackdropPress(onPress: () => void): BackdropPressHandlers {
  const started = useRef(false);
  const ended = useRef(false);
  return {
    onMouseDown: (event) => {
      started.current = event.target === event.currentTarget;
      ended.current = false;
    },
    onMouseUp: (event) => {
      ended.current = event.target === event.currentTarget;
    },
    onClick: () => {
      const pressed = started.current && ended.current;
      started.current = false;
      ended.current = false;
      if (pressed) onPress();
    },
  };
}
