import type { IconProps } from "./types";

export function BellIcon(props: IconProps) {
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
        d="M4.167 14.167h11.666c-.92-.78-1.458-1.9-1.458-3.334V8.542a4.375 4.375 0 10-8.75 0v2.291c0 1.434-.538 2.554-1.458 3.334zM8.333 16.667c.42.52 1 .833 1.667.833s1.247-.313 1.667-.833"
        stroke="currentColor"
        strokeWidth={1.5}
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}
