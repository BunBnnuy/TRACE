import type { ReactNode, SVGProps } from "react";

interface IconProps extends Omit<SVGProps<SVGSVGElement>, "children"> {
  size?: number;
}

function IconBase({ size = 16, children, ...props }: IconProps & { children: ReactNode }) {
  return (
    <svg
      xmlns="http://www.w3.org/2000/svg"
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth={1.8}
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
      focusable="false"
      {...props}
    >
      {children}
    </svg>
  );
}

export function CliIconSearch(props: IconProps) {
  return (
    <IconBase {...props}>
      <circle cx="11" cy="11" r="7" />
      <path d="m16.4 16.4 4.6 4.6" />
    </IconBase>
  );
}

export function CliIconRefresh(props: IconProps) {
  return (
    <IconBase {...props}>
      <path d="M20 11a8 8 0 0 0-14.3-4.2L4 8.8" />
      <path d="M4 4v4.8h4.8" />
      <path d="M4 13a8 8 0 0 0 14.3 4.2L20 15.2" />
      <path d="M20 20v-4.8h-4.8" />
    </IconBase>
  );
}

export function CliIconFolder(props: IconProps) {
  return (
    <IconBase {...props}>
      <path d="M3.5 7.5A2 2 0 0 1 5.5 5.5h4l2 2h7a2 2 0 0 1 2 2v7a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2v-9Z" />
    </IconBase>
  );
}

export function CliIconFile(props: IconProps) {
  return (
    <IconBase {...props}>
      <path d="M7 3.5h6.5l4 4v13H7a1.5 1.5 0 0 1-1.5-1.5V5A1.5 1.5 0 0 1 7 3.5Z" />
      <path d="M13.5 3.5v4h4" />
      <path d="M9 12h6M9 15.5h6" />
    </IconBase>
  );
}

export function CliIconShield(props: IconProps) {
  return (
    <IconBase {...props}>
      <path d="M12 3 19.5 6v5.4c0 4.5-3.1 8.1-7.5 9.6-4.4-1.5-7.5-5.1-7.5-9.6V6L12 3Z" />
      <path d="m8.8 12 2.2 2.2 4.2-4.5" />
    </IconBase>
  );
}

export function CliIconAlert(props: IconProps) {
  return (
    <IconBase {...props}>
      <path d="M10.3 4.4 2.9 17.4a2 2 0 0 0 1.7 3h14.8a2 2 0 0 0 1.7-3L13.7 4.4a2 2 0 0 0-3.4 0Z" />
      <path d="M12 9.2v4.2" />
      <path d="M12 16.6h.01" strokeWidth={2.4} />
    </IconBase>
  );
}

export function CliIconCheck(props: IconProps) {
  return (
    <IconBase strokeWidth={2.4} {...props}>
      <path d="m5 12.6 4.4 4.4L19 7.4" />
    </IconBase>
  );
}

export function CliIconX(props: IconProps) {
  return (
    <IconBase {...props}>
      <path d="M6 6l12 12M18 6 6 18" />
    </IconBase>
  );
}
