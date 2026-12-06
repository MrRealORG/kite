// Small controls in the style of Uiverse (CSS-only motion) and Watermelon UI cards.
import { motion } from 'motion/react';
import type { ReactNode } from 'react';

export function Toggle({ on, onChange, label }: { on: boolean; onChange: (v: boolean) => void; label: string }) {
  return (
    <button
      role="switch"
      aria-checked={on}
      aria-label={label}
      className="kite-switch"
      data-on={on}
      onClick={() => onChange(!on)}
    >
      <span className="kite-switch-knob">
        <svg viewBox="0 0 20 20" aria-hidden="true">
          {on ? <path d="M5 10.5l3 3 7-7" /> : <path d="M6 6l8 8M14 6l-8 8" />}
        </svg>
      </span>
    </button>
  );
}

export function Segmented<T extends string>({
  value,
  options,
  onChange,
  id
}: {
  value: T;
  options: { value: T; label: string; icon?: ReactNode }[];
  onChange: (v: T) => void;
  id: string;
}) {
  return (
    <div className="segmented" role="radiogroup">
      {options.map(o => (
        <button
          key={o.value}
          role="radio"
          aria-checked={value === o.value}
          className="segmented-item"
          onClick={() => onChange(o.value)}
        >
          {value === o.value && (
            <motion.span layoutId={`seg-${id}`} className="segmented-pill" transition={{ duration: 0.3, ease: [0.22, 1, 0.36, 1] }} />
          )}
          <span className="relative z-10 flex items-center gap-1.5">
            {o.icon}
            {o.label}
          </span>
        </button>
      ))}
    </div>
  );
}

export function Button({
  children,
  onClick,
  variant = 'primary',
  disabled,
  className = ''
}: {
  children: ReactNode;
  onClick?: () => void;
  variant?: 'primary' | 'ghost' | 'danger';
  disabled?: boolean;
  className?: string;
}) {
  return (
    <button className={`kite-btn kite-btn-${variant} ${className}`} onClick={onClick} disabled={disabled}>
      <span className="kite-btn-shine" />
      <span className="relative z-10 flex items-center justify-center gap-2">{children}</span>
    </button>
  );
}

export function Row({ title, hint, children }: { title: string; hint?: string; children: ReactNode }) {
  return (
    <div className="setting-row">
      <div className="min-w-0">
        <div className="text-[13.5px] font-medium">{title}</div>
        {hint && <div className="mt-0.5 text-[12.5px] leading-snug" style={{ color: 'var(--muted)' }}>{hint}</div>}
      </div>
      <div className="shrink-0">{children}</div>
    </div>
  );
}

export function Card({ title, children, className = '' }: { title?: string; children: ReactNode; className?: string }) {
  return (
    <section className={`glass-card ${className}`}>
      {title && <h3>{title}</h3>}
      {children}
    </section>
  );
}

/** A kite-shaped loader (Uiverse-style): four diamonds chasing each other. */
export function KiteLoader() {
  return (
    <span className="kite-loader" aria-label="Loading">
      <i /><i /><i /><i />
    </span>
  );
}
