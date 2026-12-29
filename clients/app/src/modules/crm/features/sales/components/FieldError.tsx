import React, { useEffect, useRef } from 'react';

/** Why a field was refused. A phone shows only part of a form, so it scrolls into view. */
const FieldError: React.FC<{ message: string }> = ({ message }) => {
  const ref = useRef<HTMLSpanElement>(null);
  useEffect(() => ref.current?.scrollIntoView?.({ block: 'nearest' }), [message]);
  return (
    <span ref={ref} role="alert" style={{ fontSize: 12, color: '#ef4444' }}>
      {message}
    </span>
  );
};

export default FieldError;
