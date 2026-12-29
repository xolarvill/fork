export function ForkLogo({ size = 24 }: { size?: number }) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 32 32"
      fill="none"
      xmlns="http://www.w3.org/2000/svg"
      className="shrink-0"
      aria-label="Fork"
    >
      <rect width="32" height="32" rx="8" fill="#18181B" />
      <path
        d="M11.5 9V23"
        stroke="white"
        strokeWidth="2.4"
        strokeLinecap="round"
      />
      <path
        d="M11.5 18L20.5 14V9.5"
        stroke="white"
        strokeWidth="2.4"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
      <circle cx="11.5" cy="8.7" r="2.6" fill="white" />
      <circle cx="20.5" cy="8.7" r="2.6" fill="white" />
      <circle cx="11.5" cy="23.2" r="2.6" fill="white" />
    </svg>
  );
}
