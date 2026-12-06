// Kite's own look settings, kept on this PC (localStorage). The engine's settings live in dsa.
import { useSyncExternalStore } from 'react';

export type Motion = 'full' | 'reduced' | 'off';
export type Sky = 'auto' | 'day' | 'dusk' | 'night';
export type Accent = 'sky' | 'sunset' | 'mint' | 'violet';

export type Prefs = {
  motion: Motion;
  sky: Sky;
  accent: Accent;
  sounds: boolean;
  closeAfterLaunch: boolean;
  compact: boolean;
};

const KEY = 'kite.prefs';

/** Weak PCs start with lighter motion; the user can change it in Settings. */
function guessMotion(): Motion {
  const cores = navigator.hardwareConcurrency ?? 4;
  const memory = (navigator as any).deviceMemory ?? 4;
  if (window.matchMedia?.('(prefers-reduced-motion: reduce)').matches) return 'reduced';
  return cores <= 2 || memory <= 2 ? 'reduced' : 'full';
}

const defaults = (): Prefs => ({
  motion: guessMotion(),
  sky: 'auto',
  accent: 'sky',
  sounds: false,
  closeAfterLaunch: true,
  compact: false
});

let current: Prefs = { ...defaults(), ...safeRead() };
const listeners = new Set<() => void>();

function safeRead(): Partial<Prefs> {
  try {
    return JSON.parse(localStorage.getItem(KEY) ?? '{}');
  } catch {
    return {};
  }
}

export function setPref<K extends keyof Prefs>(key: K, value: Prefs[K]) {
  current = { ...current, [key]: value };
  localStorage.setItem(KEY, JSON.stringify(current));
  applyToDocument();
  listeners.forEach(l => l());
}

export function usePrefs(): Prefs {
  return useSyncExternalStore(
    l => {
      listeners.add(l);
      return () => listeners.delete(l);
    },
    () => current
  );
}

export const useMotion = () => usePrefs().motion;

/** The sky to paint now: `auto` follows the clock. */
export function skyNow(sky: Sky): Exclude<Sky, 'auto'> {
  if (sky !== 'auto') return sky;
  const h = new Date().getHours() + new Date().getMinutes() / 60;
  if (h >= 6 && h < 17.5) return 'day';
  if (h >= 17.5 && h < 19) return 'dusk';
  return 'night';
}

export function applyToDocument() {
  const root = document.documentElement;
  root.dataset.motion = current.motion;
  root.dataset.sky = skyNow(current.sky);
  root.dataset.accent = current.accent;
  root.dataset.compact = String(current.compact);
}

// "Auto" sky follows the clock: look again every few minutes.
setInterval(() => {
  if (current.sky !== 'auto') return;
  current = { ...current };
  applyToDocument();
  listeners.forEach(l => l());
}, 5 * 60 * 1000);

// Nothing moves while the window is minimised or covered.
document.addEventListener('visibilitychange', () => {
  document.documentElement.dataset.hidden = String(document.hidden);
});
