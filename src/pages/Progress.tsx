import React from 'react';

/** Progress of a download, along the bottom line of its row. `value` goes from 0 to 1. */
export const Progress = ({ value, label }: { value: number; label: string }) => (
  <span
    className="hub-progress"
    role="progressbar"
    aria-label={label}
    aria-valuemin={0}
    aria-valuemax={100}
    aria-valuenow={Math.round(value * 100)}
    style={{ '--at': value } as React.CSSProperties}
  />
);
