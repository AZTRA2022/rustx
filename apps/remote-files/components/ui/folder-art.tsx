// The folder of a card: a dark back with its tab, two sheets of paper,
// and a frosted front that carries the machine's name.
export function FolderArt({ label = "", className = "" }: { label?: string; className?: string }) {
  return (
    <svg viewBox="0 0 156 130" className={className} aria-hidden="true">
      <defs>
        <linearGradient id="fa-front" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" stopColor="#6b6b6b" />
          <stop offset="0.55" stopColor="#555555" />
          <stop offset="1" stopColor="#474747" />
        </linearGradient>
        <radialGradient id="fa-glow" cx="0.62" cy="0.55" r="0.45">
          <stop offset="0" stopColor="#8a8a8a" stopOpacity="0.55" />
          <stop offset="1" stopColor="#8a8a8a" stopOpacity="0" />
        </radialGradient>
        <linearGradient id="fa-paper" x1="0" y1="0" x2="1" y2="1">
          <stop offset="0" stopColor="#ffffff" />
          <stop offset="1" stopColor="#d9d9d9" />
        </linearGradient>
      </defs>
      <rect x="4" y="2" width="148" height="104" rx="12" fill="#2e2e2e" />
      <path d="M30 12 h56 l14 18 v40 h-70 z" fill="url(#fa-paper)" opacity="0.92" />
      <path d="M86 12 l14 18 h-12 a2 2 0 0 1 -2 -2 z" fill="#bdbdbd" />
      <path d="M20 22 h52 l20 24 v30 h-72 z" fill="url(#fa-paper)" />
      <path d="M72 22 l20 24 h-16 a4 4 0 0 1 -4 -4 z" fill="#c9c9c9" />
      <path d="M0 40 a10 10 0 0 1 10 -10 h70 a10 10 0 0 1 8 4 l8 10 h50 a10 10 0 0 1 10 10 v64 a12 12 0 0 1 -12 12 h-132 a12 12 0 0 1 -12 -12 z" fill="url(#fa-front)" opacity="0.96" />
      <path d="M0 40 a10 10 0 0 1 10 -10 h70 a10 10 0 0 1 8 4 l8 10 h50 a10 10 0 0 1 10 10 v64 a12 12 0 0 1 -12 12 h-132 a12 12 0 0 1 -12 -12 z" fill="url(#fa-glow)" />
      <path d="M1 41 a9 9 0 0 1 9 -9 h70 a9 9 0 0 1 7 3.5 l8 10 h51 a9 9 0 0 1 9 9" fill="none" stroke="#ffffff" strokeOpacity="0.18" />
      {label ? (
        <text x="14" y="104" fill="#a9a9a9" fontSize="15" fontFamily="Inter, sans-serif" textDecoration="underline">
          {label.length > 14 ? label.slice(0, 13) + "…" : label}
        </text>
      ) : null}
    </svg>
  );
}

// The mark of the app: three folded bands making a triangle.
export function LogoMark({ className = "" }: { className?: string }) {
  return (
    <svg viewBox="0 0 24 24" className={className} aria-hidden="true" fill="none" stroke="currentColor" strokeWidth="1.7" strokeLinejoin="round">
      <path d="M12 2.5 L22 20 H2 Z" />
      <path d="M12 8.5 L17 17.5 H7 Z" />
      <path d="M12 2.5 L7 17.5 M22 20 L12 8.5 M2 20 L17 17.5" strokeOpacity="0.85" />
    </svg>
  );
}
