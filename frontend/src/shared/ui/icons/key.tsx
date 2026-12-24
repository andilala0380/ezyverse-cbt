import type { IconProps } from "./types";

export function KeyIcon(props: IconProps) {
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
        d="M12.5 7.5a2.5 2.5 0 11-5 0 2.5 2.5 0 015 0zM10 10v7.5M10 13.333h2.5M10 15.833h1.667"
        stroke="currentColor"
        strokeWidth={1.5}
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}
