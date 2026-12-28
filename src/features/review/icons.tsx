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

export function IconBug(props: IconProps) {
  return (
    <IconBase {...props}>
      <rect x="7.5" y="8" width="9" height="11" rx="4.5" />
      <path d="M9.5 8V6.5a2.5 2.5 0 0 1 5 0V8" />
      <path d="M3.5 11h4M16.5 11h4M3.5 16h4M16.5 16h4M5 7.5l2.5 2M19 7.5l-2.5 2M6 20l2.2-2.2M18 20l-2.2-2.2" />
    </IconBase>
  );
}

export function IconChevronLeft(props: IconProps) {
  return (
    <IconBase {...props}>
      <path d="m14.5 6-6 6 6 6" />
    </IconBase>
  );
}

export function IconChevronRight(props: IconProps) {
  return (
    <IconBase {...props}>
      <path d="m9.5 6 6 6-6 6" />
    </IconBase>
  );
}

export function IconFirst(props: IconProps) {
  return (
    <IconBase {...props}>
      <path d="M6.5 6v12" />
      <path d="m17 6-6 6 6 6" />
    </IconBase>
  );
}

export function IconLast(props: IconProps) {
  return (
    <IconBase {...props}>
      <path d="M17.5 6v12" />
      <path d="m7 6 6 6-6 6" />
    </IconBase>
  );
}

export function IconCamera(props: IconProps) {
  return (
    <IconBase {...props}>
      <path d="M4.5 8.5h3l1.2-2h6.6l1.2 2h3a1.5 1.5 0 0 1 1.5 1.5v8A1.5 1.5 0 0 1 19.5 19.5h-15A1.5 1.5 0 0 1 3 18v-8a1.5 1.5 0 0 1 1.5-1.5Z" />
      <circle cx="12" cy="13.5" r="3.4" />
    </IconBase>
  );
}

export function IconFlag(props: IconProps) {
  return (
    <IconBase {...props}>
      <path d="M6 21V4" />
      <path d="M6 5h11l-2 4 2 4H6" />
    </IconBase>
  );
}

export function IconCursor(props: IconProps) {
  return (
    <IconBase {...props}>
      <path d="M5.6 3.8 18.6 11l-5.6 1.5-2.5 5.5L5.6 3.8Z" />
      <path d="m14.2 14 5.2 5.2" />
    </IconBase>
  );
}

export function IconAlert(props: IconProps) {
  return (
    <IconBase {...props}>
      <path d="M10.3 4.4 2.9 17.4a2 2 0 0 0 1.7 3h14.8a2 2 0 0 0 1.7-3L13.7 4.4a2 2 0 0 0-3.4 0Z" />
      <path d="M12 9.2v4.2" />
      <path d="M12 16.6h.01" strokeWidth={2.4} />
    </IconBase>
  );
}

export function IconCheck(props: IconProps) {
  return (
    <IconBase strokeWidth={2.4} {...props}>
      <path d="m5 12.6 4.4 4.4L19 7.4" />
    </IconBase>
  );
}

export function IconInfo(props: IconProps) {
  return (
    <IconBase {...props}>
      <circle cx="12" cy="12" r="9" />
      <path d="M12 11v5" />
      <path d="M12 7.6h.01" strokeWidth={2.4} />
    </IconBase>
  );
}

export function IconShield(props: IconProps) {
  return (
    <IconBase {...props}>
      <path d="M12 3 19.5 6v5.4c0 4.5-3.1 8.1-7.5 9.6-4.4-1.5-7.5-5.1-7.5-9.6V6L12 3Z" />
      <path d="m8.8 12 2.2 2.2 4.2-4.5" />
    </IconBase>
  );
}

export function IconImage(props: IconProps) {
  return (
    <IconBase {...props}>
      <rect x="3" y="4.5" width="18" height="15" rx="2.5" />
      <circle cx="8.5" cy="9.5" r="1.5" />
      <path d="m21 15-5-5L5.5 19.5" />
    </IconBase>
  );
}

export function IconRefresh(props: IconProps) {
  return (
    <IconBase {...props}>
      <path d="M20 11a8 8 0 0 0-14.3-4.2L4 8.8" />
      <path d="M4 4v4.8h4.8" />
      <path d="M4 13a8 8 0 0 0 14.3 4.2L20 15.2" />
      <path d="M20 20v-4.8h-4.8" />
    </IconBase>
  );
}
