import type { ReactNode } from "react";

const dots = (...at: [number, number, number][]) => (
  <g fill="currentColor" stroke="none">
    {at.map(([cx, cy, r]) => (
      <circle key={`${cx} ${cy}`} cx={cx} cy={cy} r={r} />
    ))}
  </g>
);
const star = "M12 3.8l2.5 5.2 5.7.8-4.1 4 1 5.7-5.1-2.7-5.1 2.7 1-5.7-4.1-4 5.7-.8z";

const SHAPES = {
  search: <path d="M4.5 11a6.5 6.5 0 1 0 13 0a6.5 6.5 0 1 0-13 0M16 16l4.5 4.5" />,
  close: <path d="M6 6l12 12M18 6L6 18" />,
  check: <path d="M5 12.5l4.5 4.5L19 7.5" />,
  back: <path d="M20 12H4.5M11 5.5L4.5 12l6.5 6.5" />,
  open: <path d="M6 9.5l6 6 6-6" />,
  next: <path d="M9.5 6l6 6-6 6" />,
  previous: <path d="M14.5 6l-6 6 6 6" />,
  add: <path d="M12 5v14M5 12h14" />,
  refresh: <path d="M19.5 12a7.5 7.5 0 1 1-2.2-5.3L20 9.4M20 4.4v5h-5" />,
  play: <path fill="currentColor" d="M8 5.6v12.8L18.5 12z" />,
  star: <path d={star} />,
  starred: <path fill="currentColor" d={star} />,
  dice: (
    <>
      <rect x="4" y="4" width="16" height="16" rx="4" />
      {dots([8.6, 8.6, 1.4], [15.4, 8.6, 1.4], [12, 12, 1.4], [8.6, 15.4, 1.4], [15.4, 15.4, 1.4])}
    </>
  ),
  clock: (
    <>
      <circle cx="12" cy="12" r="8.3" />
      <path d="M12 7.4V12l3.2 2" />
    </>
  ),
  calendar: (
    <>
      <rect x="4" y="5.2" width="16" height="14.8" rx="3" />
      <path d="M4 10.2h16M8.2 3.2v4M15.8 3.2v4" />
    </>
  ),
  flag: <path d="M6 21V4h12l-2.6 4.3L18 12.6H6" />,
  trophy: (
    <path d="M8 4h8v5.5a4 4 0 0 1-8 0zM8 5.8H4.4v1A3.4 3.4 0 0 0 8 10.2M16 5.8h3.6v1a3.4 3.4 0 0 1-3.6 3.4M12 13.5V17M8.3 20h7.4M9.7 17h4.6" />
  ),
  folder: <path d="M3.5 18V6.8A1.8 1.8 0 0 1 5.3 5h4.2l2.2 2.4h7a1.8 1.8 0 0 1 1.8 1.8V18a1.8 1.8 0 0 1-1.8 1.8H5.3A1.8 1.8 0 0 1 3.5 18z" />,
  picture: (
    <>
      <rect x="4" y="4" width="16" height="16" rx="3" />
      <path d="M4.5 17l4.6-4.8 3.4 3.4 2.6-2.4 4.4 4" />
      {dots([15.2, 8.8, 1.4])}
    </>
  ),
  games: (
    <>
      <path d="M7.2 7.5h9.6a4.4 4.4 0 0 1 4.3 5.3l-.6 3a2.4 2.4 0 0 1-4.2 1.1L14.8 15H9.2l-1.5 1.9a2.4 2.4 0 0 1-4.2-1.1l-.6-3a4.4 4.4 0 0 1 4.3-5.3zM8.2 9.8v3M6.7 11.3h3" />
      {dots([14.6, 12.3, 1], [17, 10.3, 1])}
    </>
  ),
  windows: <path fill="currentColor" stroke="none" d="M4 4h7.4v7.4H4zM12.6 4H20v7.4h-7.4zM4 12.6h7.4V20H4zM12.6 12.6H20V20h-7.4z" />,
  linux: (
    <>
      <path d="M8.6 9.2V7a3.4 3.4 0 0 1 6.8 0v2.2c0 2 2.8 4 2.8 7.4a6.2 4.2 0 0 1-12.4 0c0-3.4 2.8-5.4 2.8-7.4zM5.8 17.4L3.6 20h5.2M18.2 17.4l2.2 2.6h-5.2M10.6 9.4L12 10.6l1.4-1.2" />
      {dots([10.6, 7.2, 0.9], [13.4, 7.2, 0.9])}
    </>
  ),
  download: <path d="M12 4v11M7.2 10.8L12 15.6l4.8-4.8M5 20h14" />,
  compass: (
    <>
      <circle cx="12" cy="12" r="8.5" />
      <path d="M15.6 8.4l-2 5.2-5.2 2 2-5.2z" />
    </>
  ),
  heart: <path fill="currentColor" d="M12 20.2C6.4 16.1 3.6 12.8 3.6 9.2A4.6 4.6 0 0 1 12 6.6a4.6 4.6 0 0 1 8.4 2.6c0 3.6-2.8 6.9-8.4 11z" />,
  sliders: (
    <>
      <path d="M4 7h7.5M17.5 7H20M4 17h2.5M12.5 17H20" />
      <circle cx="14.5" cy="7" r="2.8" />
      <circle cx="9.5" cy="17" r="2.8" />
    </>
  ),
  palette: (
    <>
      <path d="M12 3.8a8.2 8.2 0 0 0 0 16.4c1.5 0 2-1 1.6-2.1-.6-1.6.3-2.9 2-2.9h1.8a2.9 2.9 0 0 0 2.8-3c0-4.7-3.7-8.4-8.2-8.4z" />
      {dots([8, 12, 1.2], [10, 8.2, 1.2], [14.4, 8.2, 1.2])}
    </>
  ),
  shelf: <path d="M4.5 5h3.6v14H4.5zM10.2 5h3.6v14h-3.6zM15.6 6.3l3.1-.8 3 12.6-3.1.8z" transform="translate(-.9 0)" />,
  chip: (
    <>
      <rect x="6" y="6" width="12" height="12" rx="2.5" />
      <path d="M10 10h4v4h-4zM9.5 3v3M14.5 3v3M9.5 18v3M14.5 18v3M3 9.5h3M3 14.5h3M18 9.5h3M18 14.5h3" />
    </>
  ),
  monitor: (
    <>
      <rect x="3.5" y="4.5" width="17" height="11.5" rx="2.2" />
      <path d="M8.5 20h7M12 16v4" />
      <path fill="currentColor" d="M10.6 8.2v4l3.3-2z" />
    </>
  ),
  person: <path d="M12 12.2a4.1 4.1 0 1 0 0-8.2 4.1 4.1 0 0 0 0 8.2zM4.6 20.4c.5-3.6 3.5-5.5 7.4-5.5s6.9 1.9 7.4 5.5" />,
  mail: <path d="M5.8 5h12.4A2.3 2.3 0 0 1 20.5 7.3v9.4a2.3 2.3 0 0 1-2.3 2.3H5.8a2.3 2.3 0 0 1-2.3-2.3V7.3A2.3 2.3 0 0 1 5.8 5zM4.2 6.8l7.8 6 7.8-6" />,
  works: (
    <>
      <circle cx="12" cy="12" r="8.3" />
      <path d="M8.4 12.3l2.5 2.4 4.7-5" />
    </>
  ),
  warning: (
    <>
      <path d="M12 4.2L21 19.5H3z" />
      <path d="M12 10v4.2" />
      {dots([12, 16.8, 1])}
    </>
  ),
  fails: (
    <>
      <circle cx="12" cy="12" r="8.3" />
      <path d="M9.2 9.2l5.6 5.6M14.8 9.2l-5.6 5.6" />
    </>
  ),
  verified: <path d="M12 3l2.3 1.7 2.9-.1.9 2.7 2.4 1.7-.9 2.8.9 2.7-2.4 1.7-.9 2.7-2.9-.1L12 20.6l-2.3-1.8-2.9.1-.9-2.7-2.4-1.7.9-2.7-.9-2.8 2.4-1.7.9-2.7 2.9.1zM8.6 12l2.4 2.3 4.4-4.6" />,
  info: (
    <>
      <circle cx="12" cy="12" r="8.3" />
      <path d="M12 11.2v5" />
      {dots([12, 7.9, 1.1])}
    </>
  ),
  external: <path d="M13.5 4.5h6v6M19 5l-8 8M17.5 14v3.8a1.7 1.7 0 0 1-1.7 1.7H6.2a1.7 1.7 0 0 1-1.7-1.7V8.2a1.7 1.7 0 0 1 1.7-1.7H10" />,
  settings: (
    <>
      <path
        d="M10 2h4l.6 2.7 1.6.7 2.4-1.5 2.8 2.8-1.5 2.4.7 1.6 2.4.5v3.6l-2.4.5-.7 1.6 1.5 2.4-2.8 2.8-2.4-1.5-1.6.7L14 24h-4l-.6-2.7-1.6-.7-2.4 1.5-2.8-2.8 1.5-2.4-.7-1.6-2.4-.5v-3.6l2.4-.5.7-1.6-1.5-2.4 2.8-2.8 2.4 1.5 1.6-.7Z"
        transform="translate(1.2 .3) scale(.9)"
      />
      <circle cx="12" cy="12" r="3.4" />
    </>
  ),
} satisfies Record<string, ReactNode>;

export type IconName = keyof typeof SHAPES;

export function Icon({ name, className = "size-18" }: { name: IconName; className?: string }) {
  return (
    <svg
      viewBox="0 0 24 24"
      className={`shrink-0 ${className}`}
      fill="none"
      stroke="currentColor"
      strokeWidth="1.9"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden
    >
      {SHAPES[name]}
    </svg>
  );
}
