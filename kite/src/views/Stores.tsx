// "Get apps": Google Play (like WSA builds that add it) and the open stores DSA can install.
// The engine does the work (`dsa gapps`, `dsa stores`); this screen only shows where each stands.
import { useCallback, useEffect, useState } from 'react';
import { motion } from 'motion/react';
import { KiteLoader } from '../components/ui/controls';
import { IconPlay, IconRefresh, IconTrash } from '../components/ui/icons';
import { engine, openUrl, type Gapps, type Store } from '../lib/dsa';

const ease = [0.22, 1, 0.36, 1] as const;
const PLAY = 'com.android.vending';

const STORE_TEXT: Record<string, { hint: string; colors: [string, string]; letter: string }> = {
  aurora: { hint: 'Play Store apps without a Google account.', colors: ['#7c6cf2', '#4f46e5'], letter: 'A' },
  fdroid: { hint: 'Free and open-source apps.', colors: ['#3fa9f5', '#1976d2'], letter: 'F' },
  onestore: { hint: 'Korean app store and games.', colors: ['#ff6a3d', '#e8452c'], letter: '1' }
};

export default function Stores({ say, reloadApps }: { say: (t: string, bad?: boolean) => void; reloadApps: () => void }) {
  const [gapps, setGapps] = useState<Gapps | null>();
  const [stores, setStores] = useState<Store[] | null>();
  const [busy, setBusy] = useState<string>();
  const [sure, setSure] = useState(false);

  const load = useCallback(() => {
    engine.gapps().then(setGapps).catch(() => setGapps(null));
    engine.stores().then(setStores).catch(() => setStores(null));
  }, []);
  useEffect(load, [load]);

  const run = async (key: string, work: () => Promise<void>, ok: string) => {
    if (busy) return;
    setBusy(key);
    try {
      await work();
      say(ok);
      reloadApps();
    } catch (e) {
      say(String((e as Error).message ?? e), true);
    }
    setBusy(undefined);
    load();
  };

  const playOn = !!gapps?.installed && !gapps.reinstall_needed;
  const id = gapps?.android?.device_id;

  return (
    <section className="sheet glass mt-5 flex-1">
      <div className="sheet-body pt-4">
        <motion.div
          className="play-card"
          initial={{ opacity: 0, y: 14 }}
          animate={{ opacity: 1, y: 0 }}
          transition={{ duration: 0.45, ease }}
        >
          <PlayLogo />
          <div className="min-w-0 flex-1">
            <div className="text-[17px] font-extrabold">Google Play Store</div>
            <div className="mt-1 text-[13px] leading-snug" style={{ color: 'var(--muted)' }}>
              {gapps === undefined
                ? 'Checking…'
                : gapps === null
                  ? 'Start Android first, then come back here.'
                  : busy === 'play'
                    ? 'Downloading Google Play. This takes a few minutes, keep Kite open.'
                    : gapps.restart_needed
                      ? 'Almost there. Restart Android to finish.'
                      : playOn
                        ? 'Installed. App availability depends on Google Play and your device.'
                        : 'Compatibility depends on the app and device certification.'}
            </div>
          </div>
          <div className="flex shrink-0 items-center gap-2">
            {busy === 'play' ? (
              <span className="btn btn-glass glass"><KiteLoader /> Installing</span>
            ) : gapps?.restart_needed ? (
              <button className="btn btn-primary" onClick={() => run('restart', engine.restart, 'Android restarted')}>
                {busy === 'restart' ? <KiteLoader /> : <IconRefresh className="h-4 w-4" />} Restart Android
              </button>
            ) : playOn ? (
              <>
                <button className="btn btn-primary" onClick={() => run('open', () => engine.launch(PLAY), 'Play Store is open')}>
                  {busy === 'open' ? <KiteLoader /> : <IconPlay className="h-4 w-4" />} Open
                </button>
                {sure ? (
                  <button className="btn btn-danger" onClick={() => (setSure(false), run('remove', engine.gappsRemove, 'Google Play removed'))}>Remove?</button>
                ) : (
                  <button className="icon-btn" onClick={() => setSure(true)} aria-label="Remove Google Play"><IconTrash className="h-4 w-4" /></button>
                )}
              </>
            ) : (
              <button className="btn btn-primary" disabled={gapps === undefined} onClick={() => run('play', engine.gappsInstall, 'Google Play installed. Restart Android to finish.')}>
                Install
              </button>
            )}
          </div>
        </motion.div>

        {playOn && id && (
          <motion.div className="note-card" initial={{ opacity: 0 }} animate={{ opacity: 1 }} transition={{ duration: 0.4, delay: 0.1 }}>
            <div className="min-w-0 flex-1">
              <div className="text-[13.5px] font-semibold">Google says "device not certified"?</div>
              <div className="mt-0.5 text-[12.5px] leading-snug" style={{ color: 'var(--muted)' }}>
                Register once with this ID: <span className="mono">{id}</span>. Then wait a few minutes and restart Android.
              </div>
            </div>
            <button className="btn btn-glass glass shrink-0" onClick={() => navigator.clipboard?.writeText(id).then(() => say('ID copied'))}>Copy ID</button>
            <button className="btn btn-glass glass shrink-0" onClick={() => openUrl(gapps!.registration_url)}>Register</button>
          </motion.div>
        )}

        <div className="group-title mt-3">Other stores</div>
        <div className="store-grid">
          {stores === undefined && <div className="flex items-center gap-3 p-3" style={{ color: 'var(--muted)' }}><KiteLoader /> Checking…</div>}
          {stores === null && <div className="p-3 text-[13px]" style={{ color: 'var(--muted)' }}>Start Android to see the stores.</div>}
          {stores?.map((s, i) => {
            const t = STORE_TEXT[s.id] ?? { hint: '', colors: ['#64748b', '#475569'] as [string, string], letter: s.name[0] };
            return (
              <motion.div
                key={s.id}
                className="store"
                initial={{ opacity: 0, y: 10 }}
                animate={{ opacity: 1, y: 0 }}
                transition={{ duration: 0.35, delay: 0.08 + i * 0.05, ease }}
              >
                <div className="app-icon" style={{ background: `linear-gradient(160deg, ${t.colors[0]}, ${t.colors[1]})` }}><span>{t.letter}</span></div>
                <div className="min-w-0 flex-1">
                  <div className="text-[14px] font-bold">{s.name}</div>
                  <div className="text-[12.5px] leading-snug" style={{ color: 'var(--muted)' }}>{s.installed ? `Installed${s.version ? ` · v${s.version}` : ''}` : t.hint}</div>
                </div>
                {s.installed ? (
                  <button className="btn btn-glass glass" onClick={() => run(s.id, () => engine.launch(s.package), `${s.name} is open`)}>
                    {busy === s.id ? <KiteLoader /> : 'Open'}
                  </button>
                ) : (
                  <button className="btn btn-glass glass" onClick={() => run(s.id, () => engine.storeInstall(s.id), `${s.name} installed`)}>
                    {busy === s.id ? <KiteLoader /> : 'Install'}
                  </button>
                )}
              </motion.div>
            );
          })}
        </div>
        <p className="mt-4 px-1 text-[12px] leading-snug" style={{ color: 'var(--faint)' }}>
          Kite doesn't ship these stores; each one downloads from its official source. Google's apps follow Google's terms. Banking apps and some games may still refuse to run.
        </p>
      </div>
    </section>
  );
}

/** The Play triangle, drawn flat in its four colours (no glow). */
function PlayLogo() {
  return (
    <div className="play-logo">
      <svg viewBox="0 0 48 48" className="h-8 w-8">
        <path d="M9 5.5 27.5 24 9 42.5c-.6-.4-1-1.1-1-1.9V7.4c0-.8.4-1.5 1-1.9z" fill="#00c3ff" />
        <path d="M33.7 17.8 27.5 24 9 5.5c.6-.4 1.5-.5 2.3 0z" fill="#00e676" />
        <path d="M33.7 30.2 11.3 42.5c-.8.5-1.7.4-2.3 0L27.5 24z" fill="#ff3a44" />
        <path d="m33.7 17.8 6.1 3.4c2.2 1.2 2.2 4.4 0 5.6l-6.1 3.4-6.2-6.2z" fill="#ffd400" />
      </svg>
    </div>
  );
}
