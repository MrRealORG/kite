import { useEffect, useRef } from 'react';
import { useMotion } from '../lib/prefs';

/**
 * The Kite mascot: a kite on a string, drawn in one SVG and moved by one requestAnimationFrame
 * loop that writes attributes directly (no React renders per frame), so it costs next to
 * nothing on an old PC. With animations off it draws one still frame.
 *
 *  float  idles in a soft breeze
 *  climb  works: rises with `altitude` (0..1), a stronger wind
 *  soar   success: a loop-the-loop and a burst of sparks
 *  fall   error: the string snaps, the kite tumbles out of the sky
 */
export type KiteMode = 'float' | 'climb' | 'soar' | 'fall';

type Props = {
  mode: KiteMode;
  altitude?: number;
  className?: string;
  /** Called once the kite has left the sky after a fall. */
  onFallen?: () => void;
};

const W = 400;
const H = 300;
// The string comes up out of the clouds from someone holding it off-screen.
const ANCHOR = { x: -40, y: 380 };
const GROUND = 420;
const TAIL_BOWS = 9;

type P = { x: number; y: number };

const lerp = (a: number, b: number, t: number) => a + (b - a) * t;
const quad = (a: P, c: P, b: P, t: number): P => ({
  x: (1 - t) * (1 - t) * a.x + 2 * (1 - t) * t * c.x + t * t * b.x,
  y: (1 - t) * (1 - t) * a.y + 2 * (1 - t) * t * c.y + t * t * b.y
});
const rotate = (p: P, deg: number): P => {
  const r = (deg * Math.PI) / 180;
  return { x: p.x * Math.cos(r) - p.y * Math.sin(r), y: p.x * Math.sin(r) + p.y * Math.cos(r) };
};

export default function KiteScene({ mode, altitude = 0.5, className, onFallen }: Props) {
  const motion = useMotion();
  const kite = useRef<SVGGElement>(null);
  const string = useRef<SVGPathElement>(null);
  const loose = useRef<SVGPathElement>(null);
  const tail = useRef<SVGPathElement>(null);
  const bows = useRef<(SVGPathElement | null)[]>([]);
  const sparks = useRef<SVGGElement>(null);

  // What the loop reads, kept in refs so changing it never restarts the loop.
  const target = useRef({ mode, altitude });
  target.current = { mode, altitude };
  const fallen = useRef(onFallen);
  fallen.current = onFallen;

  useEffect(() => {
    let frame = 0;
    let last = performance.now();
    let t = 0;
    let alt = altitude;
    let modeSince = 0;
    let lastMode: KiteMode = mode;
    let fallStart: { k: P; rot: number; snap: P } | null = null;
    let reported = false;
    // At most 30 redraws a second (20 on Light): smooth to the eye, cheap without a GPU.
    const minStep = motion === 'reduced' ? 1000 / 20 : 1000 / 30;

    const draw = (now: number) => {
      const dt = Math.min(0.05, (now - last) / 1000);
      if (motion !== 'off' && now - last < minStep - 2) {
        frame = requestAnimationFrame(draw);
        return;
      }
      last = now;
      t += motion === 'off' ? 0 : dt;
      const { mode: m, altitude: want } = target.current;
      if (m !== lastMode) {
        lastMode = m;
        modeSince = t;
        if (m !== 'fall') {
          fallStart = null;
          reported = false;
        }
      }
      const since = t - modeSince;

      // Wind: gentle when floating, gusty while working.
      const gust = m === 'climb' ? 1.6 : 1;
      alt = lerp(alt, m === 'soar' ? 0.49 : want, Math.min(1, dt * 2.2));
      let k: P = {
        x: 262 + 16 * Math.sin(t * 0.6 * gust) + 5 * Math.sin(t * 1.9 * gust),
        y: lerp(212, 64, alt) + 9 * Math.sin(t * 0.9 * gust) + 3 * Math.sin(t * 2.6)
      };
      let rot = 7 * Math.sin(t * 0.8 * gust) + 2 * Math.sin(t * 2.3);

      if (m === 'soar' && since < 1.4) {
        // One loop-the-loop.
        const a = (since / 1.4) * Math.PI * 2;
        k = { x: k.x + 34 * Math.sin(a), y: k.y - 34 * (1 - Math.cos(a)) };
        rot += (since / 1.4) * 360;
      }

      let sag = 26 + 10 * Math.sin(t * 0.7);
      const control: P = { x: lerp(ANCHOR.x, k.x, 0.55), y: lerp(ANCHOR.y, k.y, 0.5) + sag };

      if (m === 'fall') {
        if (!fallStart) fallStart = { k, rot, snap: quad(ANCHOR, control, k, 0.55) };
        const f = Math.max(0, since - 0.22);
        const g = 260;
        k = {
          x: fallStart.k.x + 46 * f + 14 * Math.sin(f * 5),
          y: fallStart.k.y - 30 * f + 0.5 * g * f * f
        };
        rot = fallStart.rot + 420 * f + 30 * Math.sin(f * 7);
        // The broken end the kite drags, and the slack piece still tied to the spool.
        const trail: P = { x: k.x - 40 - 10 * Math.sin(f * 6), y: k.y + 46 + 6 * Math.cos(f * 5) };
        string.current?.setAttribute(
          'd',
          `M${k.x},${k.y} Q${lerp(k.x, trail.x, 0.5) + 14 * Math.sin(f * 8)},${lerp(k.y, trail.y, 0.5)} ${trail.x},${trail.y}`
        );
        const drop = Math.min(GROUND - 4, fallStart.snap.y + 0.5 * g * 0.7 * f * f);
        const endX = fallStart.snap.x - 30 * f;
        const mid: P = { x: lerp(ANCHOR.x, endX, 0.5), y: Math.min(GROUND, lerp(ANCHOR.y, drop, 0.5) + 30 + 40 * f) };
        loose.current?.setAttribute('d', `M${ANCHOR.x},${ANCHOR.y} Q${mid.x},${mid.y} ${endX},${drop}`);
        loose.current?.setAttribute('opacity', '1');
        if (!reported && (k.y > H + 80 || motion === 'off')) {
          reported = true;
          fallen.current?.();
        }
      } else {
        string.current?.setAttribute(
          'd',
          `M${ANCHOR.x},${ANCHOR.y} Q${control.x},${control.y} ${k.x},${k.y}`
        );
        loose.current?.setAttribute('opacity', '0');
      }

      // Yaw: the kite turns a little in the wind, so it looks like a real 3D sail, not a sticker.
      const yaw = m === 'fall' ? Math.cos(t * 9) : 0.86 + 0.14 * Math.cos(t * 0.7 * gust + 1);
      kite.current?.setAttribute('transform', `translate(${k.x} ${k.y}) rotate(${rot}) scale(${yaw.toFixed(3)} 1)`);

      // The tail hangs from the kite's foot and ripples in the wind.
      const foot = rotate({ x: 0, y: 30 }, rot);
      let p: P = { x: k.x + foot.x, y: k.y + foot.y };
      let d = `M${p.x},${p.y}`;
      const pts: P[] = [];
      for (let i = 1; i <= TAIL_BOWS; i++) {
        const wave = Math.sin(t * 4.2 * gust - i * 0.75) * (3 + i * 0.9);
        const q = { x: p.x - 9 + wave * 0.5, y: p.y + 10 };
        const qq = { x: q.x + wave, y: q.y };
        d += ` Q${p.x + wave},${p.y + 6} ${qq.x},${qq.y}`;
        pts.push(qq);
        p = qq;
      }
      tail.current?.setAttribute('d', d);
      pts.forEach((pt, i) => {
        const bow = bows.current[i];
        if (!bow) return;
        const spin = 30 * Math.sin(t * 5 - i * 0.8);
        bow.setAttribute('transform', `translate(${pt.x} ${pt.y}) rotate(${spin})`);
      });

      if (sparks.current) {
        const show = m === 'soar' && since > 0.9 && since < 1.9;
        sparks.current.setAttribute('opacity', show ? String(1 - (since - 0.9)) : '0');
        sparks.current.setAttribute(
          'transform',
          `translate(${k.x} ${k.y}) scale(${show ? 0.6 + (since - 0.9) * 1.1 : 0.6})`
        );
      }

      if (motion !== 'off') frame = requestAnimationFrame(draw);
    };
    frame = requestAnimationFrame(draw);
    return () => cancelAnimationFrame(frame);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [motion, motion === 'off' ? mode : 0, motion === 'off' ? altitude : 0]);

  return (
    <svg viewBox={`0 0 ${W} ${H}`} className={className} aria-hidden="true" overflow="visible">
      <defs>
        <linearGradient id="sail-tl" x1="0" y1="0" x2="1" y2="1">
          <stop offset="0" stopColor="#6087ff" />
          <stop offset="1" stopColor="#164cff" />
        </linearGradient>
        <linearGradient id="sail-tr" x1="1" y1="0" x2="0" y2="1">
          <stop offset="0" stopColor="#d1f5ff" />
          <stop offset="1" stopColor="#63dcff" />
        </linearGradient>
        <linearGradient id="sail-bl" x1="0" y1="0" x2="1" y2="1">
          <stop offset="0" stopColor="#65deff" />
          <stop offset="1" stopColor="#00aaff" />
        </linearGradient>
        <linearGradient id="sail-br" x1="1" y1="0" x2="0" y2="1">
          <stop offset="0" stopColor="#234bff" />
          <stop offset="1" stopColor="#0d26cc" />
        </linearGradient>
      </defs>

      <path ref={string} className="kite-string" strokeWidth="0.9" fill="none" strokeLinecap="round" />
      <path ref={loose} className="kite-string" strokeWidth="0.9" fill="none" strokeLinecap="round" opacity="0" />
      <path ref={tail} stroke="#f8fafc" strokeWidth="1.6" fill="none" strokeLinecap="round" opacity=".95" />
      {Array.from({ length: TAIL_BOWS }, (_, i) => (
        <path
          key={i}
          ref={el => {
            bows.current[i] = el;
          }}
          d="M-5,-2.6 Q-2.5,0 -5,2.6 L0,0 Z M5,-2.6 Q2.5,0 5,2.6 L0,0 Z"
          fill={i % 2 ? '#164cff' : '#65deff'}
        />
      ))}

      <g ref={kite}>
        {/* soft shadow the sail casts on itself */}
        <path d="M0,-38 L26,-10 L0,30 L-26,-10 Z" fill="#001e69" opacity=".25" transform="translate(1.5 2)" />
        {/* four sail panels, lit from the top left */}
        <path d="M0,-38 L-26,-10 L0,-10 Z" fill="url(#sail-tl)" />
        <path d="M0,-38 L26,-10 L0,-10 Z" fill="url(#sail-tr)" />
        <path d="M-26,-10 L0,30 L0,-10 Z" fill="url(#sail-bl)" />
        <path d="M26,-10 L0,30 L0,-10 Z" fill="url(#sail-br)" />
        {/* fabric sheen */}
        <path d="M0,-38 L-26,-10 L-8,-6 Z" fill="#fff" opacity=".18" />
        {/* hem and spars */}
        <path d="M0,-38 L26,-10 L0,30 L-26,-10 Z" fill="none" stroke="#f0fdf4" strokeOpacity=".85" strokeWidth="1.1" strokeLinejoin="round" />
        <path d="M0,-38 V30" stroke="#102775" strokeWidth="1.5" strokeLinecap="round" />
        <path d="M-26,-10 Q0,-14 26,-10" stroke="#102775" strokeWidth="1.3" fill="none" strokeLinecap="round" />
        {/* bridle */}
        <path d="M0,-24 L6,4 L0,16" stroke="#1e293b" strokeOpacity=".35" strokeWidth=".6" fill="none" />
      </g>

      <g ref={sparks} opacity="0">
        {Array.from({ length: 10 }, (_, i) => {
          const a = (i / 10) * Math.PI * 2;
          return (
            <path
              key={i}
              d={`M${Math.cos(a) * 44},${Math.sin(a) * 44} L${Math.cos(a) * 60},${Math.sin(a) * 60}`}
              stroke="#fff"
              strokeWidth="2"
              strokeLinecap="round"
            />
          );
        })}
      </g>
    </svg>
  );
}
