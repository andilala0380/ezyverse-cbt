import type { IconProps } from "./types";

export function SlidersIcon(props: IconProps) {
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
        d="M3.333 6.667h6.25M14.583 6.667h2.084M3.333 13.333h2.084M10.417 13.333h6.25M14.583 6.667a2.5 2.5 0 11-5 0 2.5 2.5 0 015 0zM10.417 13.333a2.5 2.5 0 11-5 0 2.5 2.5 0 015 0z"
        stroke="currentColor"
        strokeWidth={1.5}
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}
