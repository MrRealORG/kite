import { useId } from 'react';

/**
 * Big chrome letters with real depth: a stack of darker copies makes the extrusion, a
 * mirror-like gradient fills the face, and an SVG lighting filter adds the bevel and the
 * highlight. The SVG is drawn once (nothing in it animates), so it costs nothing per frame.
 */
export default function ChromeText({ text, size = 88, className = '' }: { text: string; size?: number; className?: string }) {
  const id = useId().replace(/:/g, '');
  const depth = Math.max(4, Math.round(size / 14));
  const w = Math.round(text.length * size * 0.74 + depth * 2 + 24);
  const h = Math.round(size * 1.28 + depth);
  const base = Math.round(size * 1.0);
  const common = {
    x: '50%',
    y: base,
    textAnchor: 'middle' as const,
    fontFamily: 'KiteDisplay, Rubik, Segoe UI Black, system-ui',
    fontWeight: 900,
    fontSize: size,
    letterSpacing: size * 0.02
  };
  return (
    <svg className={`chrome-text ${className}`} viewBox={`0 0 ${w} ${h}`} width={w} height={h} role="img" aria-label={text}>
      <defs>
        <linearGradient id={`face-${id}`} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" stopColor="#ffffff" />
          <stop offset="0.28" stopColor="#e9f1f8" />
          <stop offset="0.48" stopColor="#9fb4c8" />
          <stop offset="0.52" stopColor="#eef4f9" />
          <stop offset="0.78" stopColor="#c3d3e1" />
          <stop offset="1" stopColor="#ffffff" />
        </linearGradient>
        <linearGradient id={`side-${id}`} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" stopColor="#7d93ab" />
          <stop offset="1" stopColor="#4a5f78" />
        </linearGradient>
        <filter id={`bevel-${id}`} x="-10%" y="-20%" width="120%" height="140%">
          <feGaussianBlur in="SourceAlpha" stdDeviation={size / 28} result="blur" />
          <feSpecularLighting in="blur" surfaceScale={size / 14} specularConstant="1.1" specularExponent="22" lightingColor="#ffffff" result="spec">
            <feDistantLight azimuth="235" elevation="48" />
          </feSpecularLighting>
          <feComposite in="spec" in2="SourceAlpha" operator="in" result="specIn" />
          <feComposite in="SourceGraphic" in2="specIn" operator="arithmetic" k1="0" k2="1" k3="0.85" k4="0" />
        </filter>
        <filter id={`shadow-${id}`} x="-20%" y="-30%" width="140%" height="170%">
          <feGaussianBlur stdDeviation={size / 12} />
        </filter>
      </defs>
      <text {...common} y={base + depth + size / 10} fill="rgba(30,60,90,.35)" filter={`url(#shadow-${id})`}>{text}</text>
      {Array.from({ length: depth }, (_, i) => (
        <text key={i} {...common} y={base + depth - i} fill={`url(#side-${id})`}>{text}</text>
      ))}
      <text {...common} fill={`url(#face-${id})`} stroke="rgba(255,255,255,.9)" strokeWidth={size / 70} paintOrder="stroke" filter={`url(#bevel-${id})`}>{text}</text>
    </svg>
  );
}
