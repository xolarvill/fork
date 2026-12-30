export function ForkLogo({ size = 24 }: { size?: number }) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 64 64"
      fill="none"
      xmlns="http://www.w3.org/2000/svg"
      className="shrink-0"
      aria-label="Fork"
    >
      <defs>
        <linearGradient id="forkBgGrad" x1="14" y1="0" x2="52" y2="64" gradientUnits="userSpaceOnUse">
          <stop offset="0" stopColor="#2A2A2F" />
          <stop offset="0.55" stopColor="#1B1B1F" />
          <stop offset="1" stopColor="#121215" />
        </linearGradient>
        <linearGradient id="forkBodyGrad" x1="16" y1="10" x2="46" y2="64" gradientUnits="userSpaceOnUse">
          <stop offset="0" stopColor="#FFFFFF" />
          <stop offset="0.6" stopColor="#FAF9F6" />
          <stop offset="1" stopColor="#E6E4DF" />
        </linearGradient>
        <clipPath id="forkTileClip">
          <rect x="0" y="0" width="64" height="64" rx="15" />
        </clipPath>
      </defs>

      <g clipPath="url(#forkTileClip)">
        <rect x="0" y="0" width="64" height="64" fill="url(#forkBgGrad)" />
        {/* Soft studio glow */}
        <circle cx="20" cy="14" r="34" fill="#52525B" fillOpacity="0.22" />

        {/* High-fill peeking warm-ivory dining fork IP */}
        <g transform="translate(33 41) rotate(-8) scale(1.06)">
          <path
            d="M-20 -25.5C-20 -30 -11.4 -30 -11.4 -25.5V-10.5C-11.4 -6.4 -4.3 -6.4 -4.3 -10.5V-27.2C-4.3 -31.8 4.3 -31.8 4.3 -27.2V-10.5C4.3 -6.4 11.4 -6.4 11.4 -10.5V-25.5C11.4 -30 20 -30 20 -25.5V-1C20 9.4 10.6 13.8 7.6 17.5C6.8 21.8 9.2 30 9.4 36H-9.4C-9.2 30 -6.8 21.8 -7.6 17.5C-10.6 13.8 -20 9.4 -20 -1V-25.5Z"
            fill="url(#forkBodyGrad)"
          />
          {/* Minimalist pill eyes */}
          <rect x="-8.2" y="-1.2" width="3.8" height="5.4" rx="1.9" fill="#18181B" />
          <rect x="4.4" y="-1.2" width="3.8" height="5.4" rx="1.9" fill="#18181B" />
          {/* Delicate curved smile */}
          <path
            d="M-4 7.2C-1.6 10.8 1.6 10.8 4 7.2"
            stroke="#18181B"
            strokeWidth="2.0"
            strokeLinecap="round"
          />
        </g>

        {/* Subtle inner rim */}
        <rect
          x="0.75"
          y="0.75"
          width="62.5"
          height="62.5"
          rx="14.25"
          stroke="#FFFFFF"
          strokeOpacity="0.12"
          strokeWidth="1.5"
        />
      </g>
    </svg>
  );
}
