// Icon set drawn on a 16x16 grid with thin, square-ended strokes to match the Dendro Studios website.
// Icons use `currentColor`, so they follow the surrounding text colour. Only a few marks (the record
// dot, the play triangle) are filled.
import React from 'react';

interface IconProps extends React.SVGProps<SVGSVGElement> {
  size?: number;
}

const icon = (content: React.ReactNode, strokeWidth = 1.3) => {
  const Icon = ({ size = 16, ...rest }: IconProps) => (
    <svg
      viewBox="0 0 16 16"
      width={size}
      height={size}
      fill="none"
      stroke="currentColor"
      strokeWidth={strokeWidth}
      aria-hidden="true"
      focusable="false"
      {...rest}
    >
      {content}
    </svg>
  );
  return Icon;
};

const solid = { fill: 'currentColor', stroke: 'none' } as const;

const corners = <path d="M2 5.5V2h3.5M10.5 2H14v3.5M14 10.5V14h-3.5M5.5 14H2v-3.5" />;
const monitor = (
  <>
    <rect x="1.5" y="2.5" width="13" height="9" rx="1" />
    <path d="M5.5 14h5M8 11.5V14" />
  </>
);

export const IconArea = icon(
  <>
    {corners}
    <path d="M8 6.2v3.6M6.2 8h3.6" />
  </>,
);
export const IconScreen = icon(monitor);
export const IconRecordArea = icon(
  <>
    {corners}
    <circle cx="8" cy="8" r="2" {...solid} />
  </>,
);
export const IconRecordScreen = icon(
  <>
    {monitor}
    <circle cx="8" cy="7" r="1.9" {...solid} />
  </>,
);
export const IconLibrary = icon(
  <>
    <rect x="2" y="2" width="5" height="5" />
    <rect x="9" y="2" width="5" height="5" />
    <rect x="2" y="9" width="5" height="5" />
    <rect x="9" y="9" width="5" height="5" />
  </>,
);
export const IconSearch = icon(
  <>
    <circle cx="7" cy="7" r="4.3" />
    <path d="M10.2 10.2 14 14" />
  </>,
);
export const IconClose = icon(<path d="M3.5 3.5l9 9M12.5 3.5l-9 9" />, 1.4);
export const IconMinimize = icon(<path d="M3.5 8h9" />, 1.4);
export const IconChevronRight = icon(<path d="M6 3.5 10.5 8 6 12.5" />);
export const IconChevronLeft = icon(<path d="M10 3.5 5.5 8 10 12.5" />);
export const IconChevronDown = icon(<path d="M3.5 6 8 10.5 12.5 6" />);
export const IconArrowRight = icon(<path d="M2 8h11M9 4l4 4-4 4" />, 1.4);
export const IconArrowLeft = icon(<path d="M14 8H3M7 4 3 8l4 4" />, 1.4);
export const IconExternal = icon(<path d="M4.5 11.5 11.5 4.5M6 4.5h5.5V10" />);
export const IconCheck = icon(<path d="M3 8.5l3.2 3.2L13 5" />, 1.5);
export const IconCopy = icon(
  <>
    <rect x="5.5" y="5.5" width="8" height="8" rx="1" />
    <path d="M3.5 10.5h-1v-8h8v1" />
  </>,
);
export const IconEdit = icon(<path d="M10.5 2.5l3 3L6 13H3v-3zM9 4l3 3" />);
export const IconSaveAs = icon(<path d="M8 2.5V10M4.8 6.8 8 10l3.2-3.2M2.5 13.5h11" />);
export const IconFolder = icon(<path d="M1.5 3.5v9h13v-7H8L6.5 3.5z" />);
export const IconTrash = icon(<path d="M3 4.5h10M6 4.5v-2h4v2M4.5 4.5l.6 9h5.8l.6-9" />);
export const IconText = icon(<path d="M3 4.5V3h10v1.5M8 3v10M6.2 13h3.6" />);
export const IconImage = icon(
  <>
    <rect x="2" y="3" width="12" height="10" rx="1" />
    <path d="M2.5 11.5 6 8l2.5 2.5 2-2 3 3" />
    <circle cx="10.6" cy="6" r="0.9" {...solid} />
  </>,
);
export const IconVideo = icon(
  <>
    <rect x="2" y="3.5" width="12" height="9" rx="1" />
    <path d="M6.8 6v4l3.5-2z" {...solid} />
  </>,
);
export const IconPlay = icon(<path d="M4.5 3v10l8.5-5z" {...solid} />);
export const IconPause = icon(<path d="M5.2 3.5v9M10.8 3.5v9" />, 2);
export const IconStop = icon(<rect x="4" y="4" width="8" height="8" rx="0.5" {...solid} />);
export const IconVolume = icon(
  <>
    <path d="M2.5 6.5v3H5l3 2.5v-8L5 6.5z" />
    <path d="M10.6 6a3 3 0 0 1 0 4M12.4 4.3a5.4 5.4 0 0 1 0 7.4" />
  </>,
);
export const IconMute = icon(
  <>
    <path d="M2.5 6.5v3H5l3 2.5v-8L5 6.5z" />
    <path d="M10.5 6.5l3 3M13.5 6.5l-3 3" />
  </>,
);
export const IconExpand = icon(<path d="M9.5 2.5h4v4M13.5 2.5 9 7M6.5 13.5h-4v-4M2.5 13.5 7 9" />);
export const IconMore = icon(
  <>
    <circle cx="3.5" cy="8" r="1.1" {...solid} />
    <circle cx="8" cy="8" r="1.1" {...solid} />
    <circle cx="12.5" cy="8" r="1.1" {...solid} />
  </>,
);
export const IconRetry = icon(<path d="M13 8a5 5 0 1 1-1.5-3.6M13 2.5v3.2H9.8" />);
export const IconCloud = icon(<path d="M4.6 12.5a3 3 0 0 1-.4-6 4 4 0 0 1 7.7-.9 3.3 3.3 0 0 1-.3 6.9z" />);
export const IconComputer = icon(
  <>
    <rect x="3" y="3" width="10" height="7" rx="0.8" />
    <path d="M1.5 12.5h13" />
  </>,
);
export const IconDrive = icon(<path d="M5.8 2.5h4.4l4.3 7.5-2.2 3.5H3.7L1.5 10zM5.8 2.5 10 10h4.5M10.2 2.5 3.7 13.5M1.5 10H6" />, 1.15);
export const IconChat = icon(
  <>
    <path d="M2.5 3.5h11V11h-5l-3 2.5V11h-3z" />
    <circle cx="6" cy="7.2" r="0.9" {...solid} />
    <circle cx="10" cy="7.2" r="0.9" {...solid} />
  </>,
);
export const IconCube = icon(<path d="M8 1.8 13.5 5v6L8 14.2 2.5 11V5zM2.5 5 8 8.2 13.5 5M8 8.2v6" />, 1.15);
export const IconWarning = icon(<path d="M8 2.5 14 13H2zM8 6.5v3.2M8 11v.7" />);
export const IconUndo = icon(<path d="M5.5 3 2.5 6l3 3M2.5 6h7a3.5 3.5 0 0 1 0 7H6" />);
export const IconRedo = icon(<path d="M10.5 3l3 3-3 3M13.5 6h-7a3.5 3.5 0 0 0 0 7H10" />);
export const IconCursor = icon(<path d="M3.5 2.5l9 4.2-3.9 1.4-1.4 3.9z" />);
export const IconArrowUpRight = icon(<path d="M4 12 12 4M6 4h6v6" />, 1.4);
export const IconSquare = icon(<rect x="3" y="3" width="10" height="10" />);
export const IconDrop = icon(<path d="M8 2.5c2.5 3 4 4.8 4 6.7a4 4 0 0 1-8 0c0-1.9 1.5-3.7 4-6.7z" />);
export const IconScissors = icon(
  <>
    <circle cx="4.5" cy="4.5" r="2" />
    <circle cx="4.5" cy="11.5" r="2" />
    <path d="M6.2 5.6 13.5 12M6.2 10.4 13.5 4" />
  </>,
);
/** Used for the compress action. */
export const IconShrink = icon(<path d="M2.5 6.5h4v-4M6.5 6.5 2 2M13.5 9.5h-4v4M9.5 9.5 14 14" />);
export const IconZoom = icon(
  <>
    <circle cx="7" cy="7" r="4.3" />
    <path d="M10.2 10.2 14 14M5 7h4M7 5v4" />
  </>,
);

/** Icons of the bar, drawn on a 24x24 grid with rounded strokes. */
const barIcon = (content: React.ReactNode) => {
  const Icon = ({ size = 20, ...rest }: IconProps) => (
    <svg
      viewBox="0 0 24 24"
      width={size}
      height={size}
      fill="none"
      stroke="currentColor"
      strokeWidth="1.65"
      strokeLinejoin="round"
      strokeLinecap="round"
      aria-hidden="true"
      focusable="false"
      {...rest}
    >
      {content}
    </svg>
  );
  return Icon;
};

export const IconBrightness = barIcon(
  <>
    <circle cx="12" cy="12" r="4.3" />
    <path d="M12 2v2m0 16v2M2 12h2m16 0h2M4.93 4.93l1.42 1.42m11.3 11.3 1.42 1.42M4.93 19.07l1.42-1.42m11.3-11.3 1.42-1.42" />
  </>,
);
export const IconModules = barIcon(
  <>
    <rect x="3" y="3" width="7" height="7" rx="1.5" />
    <rect x="14" y="3" width="7" height="7" rx="1.5" />
    <rect x="3" y="14" width="7" height="7" rx="1.5" />
    <path d="M14 17.5h7m-3.5-3.5v7" />
  </>,
);
export const IconUpdates = barIcon(<path d="M12 3.5v11m-4.2-4.2 4.2 4.2 4.2-4.2M4 20h16" />);
export const IconPreferences = barIcon(
  <>
    <path d="M4 7h3m4 0h9M4 17h9m4 0h3" />
    <circle cx="9" cy="7" r="2.5" />
    <circle cx="15" cy="17" r="2.5" />
  </>,
);

interface FlagProps {
  className?: string;
}

/** Flags are inline SVG because Windows does not render flag emoji. */
export const FlagFr = ({ className }: FlagProps) => (
  <svg className={className} viewBox="0 0 60 40" aria-hidden="true" focusable="false">
    <rect width="20" height="40" fill="#0055a4" />
    <rect x="20" width="20" height="40" fill="#ffffff" />
    <rect x="40" width="20" height="40" fill="#ef4135" />
  </svg>
);

export const FlagEn = ({ className }: FlagProps) => (
  <svg className={className} viewBox="0 0 60 40" aria-hidden="true" focusable="false">
    <clipPath id="dc-flag-en">
      <rect width="60" height="40" />
    </clipPath>
    <g clipPath="url(#dc-flag-en)">
      <rect width="60" height="40" fill="#012169" />
      <path d="M0 0l60 40M60 0 0 40" stroke="#ffffff" strokeWidth="8" />
      <path d="M0 0l60 40M60 0 0 40" stroke="#c8102e" strokeWidth="3" />
      <path d="M30 0v40M0 20h60" stroke="#ffffff" strokeWidth="13" />
      <path d="M30 0v40M0 20h60" stroke="#c8102e" strokeWidth="8" />
    </g>
  </svg>
);
