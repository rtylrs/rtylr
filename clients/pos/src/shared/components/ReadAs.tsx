import React from 'react';

interface ReadAsProps {
  /** Named by the field's aria-describedby. */
  id: string;
  typed: string;
  /** What the till reads from it, or null when it cannot. */
  value: number | null;
  unit: string;
}

/** Never with a comma: "1,500" would repeat the spelling that can be read two ways. */
function plain(value: number): string {
  return new Intl.NumberFormat('en-US', { useGrouping: value >= 10_000, maximumFractionDigits: 10 })
    .format(value)
    .replace(/,/g, '\u00a0');
}

/** A typed value as the till reads it, shown once it holds a comma or a point. */
const ReadAs: React.FC<ReadAsProps> = ({ id, typed, value, unit }) => {
  const shown = value !== null && /[.,\u066b\u066c]/.test(typed);
  return (
    <p id={id} role="status" className="text-start text-xs text-pos-muted break-words">
      {shown && (
        // The unit name gives the direction: "24" in an Arabic one must not land beside the value.
        <bdi>
          <bdi dir="ltr">{`= ${plain(value)}`}</bdi>
          {unit && ' '}
          {unit}
        </bdi>
      )}
    </p>
  );
};

export default ReadAs;
