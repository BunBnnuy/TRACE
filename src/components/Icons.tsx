import type { ReactNode, SVGProps } from "react";

interface IconProps extends Omit<SVGProps<SVGSVGElement>, "children"> {
  size?: number;
}

function IconBase({ size = 18, children, ...props }: IconProps & { children: ReactNode }) {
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

export function TraceMark({ size = 42 }: { size?: number }) {
  return (
    <svg
      xmlns="http://www.w3.org/2000/svg"
      width={size}
      height={size}
      viewBox="0 0 40 40"
      aria-hidden="true"
      focusable="false"
    >
      <defs>
        <linearGradient id="trace-mark-bg" x1="4" y1="2" x2="36" y2="38" gradientUnits="userSpaceOnUse">
          <stop offset="0" stopColor="#1A3945" />
          <stop offset="1" stopColor="#0B171E" />
        </linearGradient>
      </defs>
      <rect x="1" y="1" width="38" height="38" rx="11" fill="url(#trace-mark-bg)" stroke="rgba(255,255,255,0.16)" />
      <path
        d="M11 15V11H15M25 11H29V15M29 25V29H25M15 29H11V25"
        fill="none"
        stroke="#67DFC9"
        strokeWidth="2.2"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
      <circle
        cx="20"
        cy="20"
        r="7.9"
        fill="none"
        stroke="#5B82FF"
        strokeWidth="3"
        strokeDasharray="35 14.6"
        strokeLinecap="round"
        transform="rotate(-58 20 20)"
      />
      <circle cx="20" cy="20" r="3.3" fill="#FF7D5E" />
    </svg>
  );
}

export function IconSearch(props: IconProps) {
  return (
    <IconBase {...props}>
      <circle cx="11" cy="11" r="7" />
      <path d="m16.4 16.4 4.6 4.6" />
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

export function IconX(props: IconProps) {
  return (
    <IconBase {...props}>
      <path d="M6 6l12 12M18 6 6 18" />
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

export function IconAlert(props: IconProps) {
  return (
    <IconBase {...props}>
      <path d="M10.3 4.4 2.9 17.4a2 2 0 0 0 1.7 3h14.8a2 2 0 0 0 1.7-3L13.7 4.4a2 2 0 0 0-3.4 0Z" />
      <path d="M12 9.2v4.2" />
      <path d="M12 16.6h.01" strokeWidth={2.4} />
    </IconBase>
  );
}

export function IconLock(props: IconProps) {
  return (
    <IconBase {...props}>
      <rect x="5" y="10.5" width="14" height="10" rx="2.5" />
      <path d="M8 10.5V8a4 4 0 0 1 8 0v2.5" />
      <path d="M12 14.4v2.3" />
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

export function IconCursor(props: IconProps) {
  return (
    <IconBase {...props}>
      <path d="M5.6 3.8 18.6 11l-5.6 1.5-2.5 5.5L5.6 3.8Z" />
      <path d="m14.2 14 5.2 5.2" />
    </IconBase>
  );
}

export function IconHistory(props: IconProps) {
  return (
    <IconBase {...props}>
      <path d="M3.8 12a8.2 8.2 0 1 0 2.5-5.9L3.6 8.5" />
      <path d="M3.6 4.4v4.1h4.1" />
      <path d="M12 7.8v4.6l3 1.8" />
    </IconBase>
  );
}

export function IconChevronRight(props: IconProps) {
  return (
    <IconBase {...props}>
      <path d="m9 5.5 6.5 6.5L9 18.5" />
    </IconBase>
  );
}

export function IconWindow(props: IconProps) {
  return (
    <IconBase {...props}>
      <rect x="3" y="4.5" width="18" height="15" rx="2.5" />
      <path d="M3 9h18" />
      <path d="M6.6 6.8h.01M9.4 6.8h.01M12.2 6.8h.01" strokeWidth={2.2} />
    </IconBase>
  );
}

export function IconTarget(props: IconProps) {
  return (
    <IconBase {...props}>
      <circle cx="12" cy="12" r="7.8" />
      <circle cx="12" cy="12" r="2.7" />
      <path d="M12 2.2v3M12 18.8v3M2.2 12h3M18.8 12h3" />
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

export function IconFolder(props: IconProps) {
  return (
    <IconBase {...props}>
      <path d="M3.5 7.5A2 2 0 0 1 5.5 5.5h4l2 2h7A2 2 0 0 1 20.5 9.5v7a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2v-9Z" />
    </IconBase>
  );
}

export function IconRecord(props: IconProps) {
  return (
    <IconBase {...props}>
      <circle cx="12" cy="12" r="6.5" fill="currentColor" stroke="none" />
    </IconBase>
  );
}

export function IconPause(props: IconProps) {
  return (
    <IconBase {...props}>
      <path d="M8.5 5.5v13M15.5 5.5v13" />
    </IconBase>
  );
}

export function IconPlay(props: IconProps) {
  return (
    <IconBase {...props}>
      <path d="M8 5.5 18 12 8 18.5v-13Z" />
    </IconBase>
  );
}

export function IconStop(props: IconProps) {
  return (
    <IconBase {...props}>
      <rect x="6" y="6" width="12" height="12" rx="1.8" />
    </IconBase>
  );
}

export function IconDownload(props: IconProps) {
  return (
    <IconBase {...props}>
      <path d="M12 4v10.5" />
      <path d="m7.5 10.2 4.5 4.5 4.5-4.5" />
      <path d="M4.5 19h15" />
    </IconBase>
  );
}
