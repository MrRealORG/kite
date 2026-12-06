import type { ReactNode } from 'react';
import { skyNow, usePrefs } from '../lib/prefs';

/**
 * The sky behind every Kite window, in layers from far to near:
 *   gradient -> stars + moon (night) -> far clouds -> `kite` slot -> near clouds -> cloud bank.
 * Clouds and the moon are small pre-painted WebP pictures (scripts/make-sky.py). They only ever
 * move with CSS transforms, which the GPU composites without repainting, so the sky costs
 * almost no CPU even on an old PC. With animations off everything stands still.
 */
export default function Sky({ kite, children, bank = true }: { kite?: ReactNode; children?: ReactNode; bank?: boolean }) {
  const { sky } = usePrefs();
  const now = skyNow(sky);
  return (
    <div className="sky" data-now={now}>
      <div className="sky-fill" />
      {now === 'night' && (
        <>
          <div className="stars stars-a" />
          <div className="stars stars-b" />
          <div className="moon">
            <img src="/sky/moon.webp" alt="" draggable={false} />
          </div>
        </>
      )}
      {now !== 'night' && <div className="sun-haze" />}

      <img className="cloud cloud-far" src="/sky/cloud3.webp" alt="" draggable={false} />
      <img className="cloud cloud-far2" src="/sky/cloud2.webp" alt="" draggable={false} />
      {kite && <div className="sky-kite">{kite}</div>}
      <img className="cloud cloud-near" src="/sky/cloud1.webp" alt="" draggable={false} />

      {bank && (
        <>
          <div className="bank bank-back" />
          <div className="bank bank-front" />
        </>
      )}
      {children}
    </div>
  );
}
