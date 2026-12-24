import type { IconProps } from "./types";

export function FileTextIcon(props: IconProps) {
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
        d="M11.667 2.5H5.833c-.69 0-1.25.56-1.25 1.25v12.5c0 .69.56 1.25 1.25 1.25h8.334c.69 0 1.25-.56 1.25-1.25V6.25L11.667 2.5zM11.667 2.5v3.75h3.75M7.5 10.833h5M7.5 13.333h5"
        stroke="currentColor"
        strokeWidth={1.5}
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}
