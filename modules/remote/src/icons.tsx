// The signs the common set does not have, drawn on the same grid.
interface IconProps {
  size?: number;
}
const icon = (drawing: React.ReactNode) =>
  ({ size = 16 }: IconProps) => (
    <svg
      viewBox="0 0 16 16"
      width={size}
      height={size}
      fill="none"
      stroke="currentColor"
      strokeWidth={1.3}
      aria-hidden="true"
    >
      {drawing}
    </svg>
  );

export const IconSettings = icon(
  <>
    <path d="M2 5h7M13 5h1M2 11h1M7 11h7" />
    <circle cx="11" cy="5" r="1.9" />
    <circle cx="5" cy="11" r="1.9" />
  </>,
);
export const IconTerminal = icon(
  <>
    <rect x="1.8" y="2.8" width="12.4" height="10.4" rx="1.6" />
    <path d="M4.6 6l2.1 2-2.1 2M8.4 10.2h2.8" />
  </>,
);
export const IconFile = icon(<path d="M4 1.8h5l3 3v9.4H4zM9 1.8v3h3" />);
