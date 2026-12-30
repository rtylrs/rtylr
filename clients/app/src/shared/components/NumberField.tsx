import React, { useId } from 'react';
import FieldError from './FieldError';

type NumberFieldProps = Omit<
  React.InputHTMLAttributes<HTMLInputElement>,
  'type' | 'value' | 'onChange'
> & {
  /** The text as typed. `useTypedNumber` reads it when the form is saved. */
  value: string;
  onChange: (text: string) => void;
  error?: string;
  ref?: React.Ref<HTMLInputElement>;
};

/**
 * A number the form reads when it is saved. It is a text field because
 * `type="number"` drops a comma while it is typed, so "8,50" became 850, and
 * drops Arabic digits. The text stays as typed, also when it is refused.
 */
const NumberField: React.FC<NumberFieldProps> = ({ id, onChange, error, style, ...input }) => {
  const ownId = useId();
  const field = id ?? ownId;
  const problem = `${field}-problem`;
  return (
    <div style={{ minWidth: 0, display: 'flex', flexDirection: 'column', gap: 4 }}>
      <input
        inputMode="decimal"
        autoComplete="off"
        {...input}
        id={field}
        type="text"
        onChange={(event) => onChange(event.target.value)}
        aria-invalid={error ? true : input['aria-invalid']}
        aria-describedby={error ? problem : input['aria-describedby']}
        style={style}
      />
      {error && <FieldError id={problem} field={field} message={error} />}
    </div>
  );
};

export default NumberField;
