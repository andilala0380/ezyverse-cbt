// Ikon toolbar editor soal; bentuknya sederhana karena set ikon TailAdmin tidak memuatnya.
import type { ReactNode } from "react";

const icon = (children: ReactNode) => (
  <svg
    aria-hidden="true"
    className="size-4.5"
    viewBox="0 0 20 20"
    fill="none"
    stroke="currentColor"
    strokeWidth={1.6}
    strokeLinecap="round"
    strokeLinejoin="round"
  >
    {children}
  </svg>
);

const LINES = <path d="M8.5 5h8M8.5 10h8M8.5 15h8" />;

export const TOOL_ICONS = {
  bold: icon(<path strokeWidth={2.2} d="M6 4h4.5a3 3 0 010 6H6zM6 10h5.3a3 3 0 010 6H6z" />),
  italic: icon(<path d="M9 4h5M6 16h5M11.5 4l-3 12" />),
  heading: icon(<path strokeWidth={2} d="M5 4v12M14 4v12M5 10h9" />),
  quote: icon(<path d="M4 4v12M8.5 6h8M8.5 10h8M8.5 14h5" />),
  bullets: icon(
    <>
      {LINES}
      <path strokeWidth={2.6} d="M4 5h.01M4 10h.01M4 15h.01" />
    </>,
  ),
  numbers: icon(
    <>
      {LINES}
      <path strokeWidth={1.3} d="M3 4l1.2-.7v3.5M3 9.2c.3-.9 2-.7 1.8.3-.1.6-1.2 1-1.8 1.9h2" />
      <path
        strokeWidth={1.3}
        d="M3 13.6c1-.5 2 0 1.6.8-.2.3-.5.4-.9.4.6 0 1.1.3 1 .9-.1.8-1.3.9-1.9.4"
      />
    </>,
  ),
  formula: icon(<path d="M15 5.5V4H5l5 6-5 6h10v-1.5" />),
  image: icon(
    <>
      <rect x="3" y="4" width="14" height="12" rx="2" />
      <path d="M3.5 14l4-4 3 3 2-2 4 4" />
      <path strokeWidth={2.4} d="M13 7.7h.01" />
    </>,
  ),
  audio: icon(<path d="M4 8v4h2.5L10 15V5L6.5 8zM13 7.5a3.5 3.5 0 010 5M15 5.5a6.4 6.4 0 010 9" />),
  video: icon(
    <>
      <rect x="2.5" y="5" width="10.5" height="10" rx="2" />
      <path d="M13 9l4.5-2.5v7L13 11z" />
    </>,
  ),
} as const;
