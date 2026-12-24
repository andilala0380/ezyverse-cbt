import type { IconProps } from "./types";

export function TableIcon(props: IconProps) {
  return (
    <svg
      xmlns="http://www.w3.org/2000/svg"
      width={20}
      height={20}
      viewBox="0 0 20 20"
      fill="none"
      {...props}
    >
      <path
        d="M3.333 7.5h13.334M3.333 12.5h13.334M7.917 7.5v9.167M4.583 3.333h10.834c.69 0 1.25.56 1.25 1.25v10.834c0 .69-.56 1.25-1.25 1.25H4.583c-.69 0-1.25-.56-1.25-1.25V4.583c0-.69.56-1.25 1.25-1.25z"
        stroke="currentColor"
        strokeWidth={1.5}
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}
