// The parts of a PC, drawn like the icons of `shared/components/icons.tsx`.
import React from 'react';

interface IconProps {
  size?: number;
}

const icon = (content: React.ReactNode) => {
  const Icon = ({ size = 16 }: IconProps) => (
    <svg
      viewBox="0 0 16 16"
      width={size}
      height={size}
      fill="none"
      stroke="currentColor"
      strokeWidth={1.2}
      aria-hidden="true"
      focusable="false"
    >
      {content}
    </svg>
  );
  return Icon;
};

export const IconProcessor = icon(
  <>
    <rect x="4" y="4" width="8" height="8" />
    <rect x="6.5" y="6.5" width="3" height="3" />
    <path d="M6 1.8V4M10 1.8V4M6 12v2.2M10 12v2.2M1.8 6H4M1.8 10H4M12 6h2.2M12 10h2.2" />
  </>,
);
export const IconGraphics = icon(
  <>
    <path d="M1.8 2.5v11M1.8 4h12.4v7H1.8M4.5 11v2h5v-2" />
    <circle cx="6" cy="7.5" r="1.7" />
    <circle cx="11" cy="7.5" r="1.7" />
  </>,
);
export const IconBoard = icon(
  <>
    <rect x="2" y="2" width="12" height="12" />
    <rect x="4.5" y="4.5" width="4" height="4" />
    <path d="M11 4.3v4.4M4.5 11.3h4M11 11.3h.8" />
  </>,
);
export const IconChip = icon(
  <>
    <rect x="4.5" y="1.8" width="7" height="12.4" />
    <path d="M6.7 1.8a1.3 1.3 0 0 0 2.6 0M2 4.5h2.5M2 8h2.5M2 11.5h2.5M11.5 4.5H14M11.5 8H14M11.5 11.5H14" />
  </>,
);
export const IconMemory = icon(
  <path d="M1.8 4.5h12.4v6H8.8v-1H7.2v1H1.8zM4.3 6.3v2M6.8 6.3v2M9.2 6.3v2M11.7 6.3v2M3.5 10.5V12M12.5 10.5V12" />,
);
export const IconDisk = icon(
  <>
    <rect x="2" y="3" width="12" height="4.5" />
    <rect x="2" y="7.5" width="12" height="5" />
    <path d="M10.3 5.2h1.6M10.3 10h1.6" />
  </>,
);
export const IconNetwork = icon(
  <path d="M1.8 6.4a9 9 0 0 1 12.4 0M4 8.8a5.8 5.8 0 0 1 8 0M6.1 11.1a2.8 2.8 0 0 1 3.8 0M8 13v.2" />,
);
