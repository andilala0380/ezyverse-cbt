import type { IconProps } from "./types";

export function ShuffleIcon(props: IconProps) {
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
        d="M14.167 3.333l2.5 2.5-2.5 2.5M3.333 5.833h2.5c1.4 0 2.7.7 3.47 1.86l1.39 2.08a4.167 4.167 0 003.47 1.856h2.507M14.167 11.667l2.5 2.5-2.5 2.5M3.333 14.167h2.5c1.4 0 2.7-.7 3.47-1.86M16.667 5.833h-2.507c-1.4 0-2.7.7-3.47 1.86"
        stroke="currentColor"
        strokeWidth={1.5}
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}
