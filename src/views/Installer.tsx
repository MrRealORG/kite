import { useCallback, useEffect, useRef, useState } from 'react';
import { AnimatePresence, motion } from 'motion/react';
import KiteScene, { type KiteMode } from '../components/KiteScene';
import Sky from '../components/Sky';
import ChromeText from '../components/ChromeText';
import { tileColor } from '../lib/tiles';
import { KiteLoader } from '../components/ui/controls';
import { IconClose, IconRefresh } from '../components/ui/icons';
import {
  apkIcon,
  bytes,
  engine,
  fileName,
  installApk,
  openPanel,
  reasonText,
  windowControl,
  type ApkInfo
} from '../lib/dsa';
import { usePrefs } from '../lib/prefs';

/**
 * The window a double-clicked APK opens.
 *   read the file -> already installed? open it : wake Android -> send -> install -> check -> open
 * The kite climbs with the progress, loops when the app opens, and falls if anything fails.
 */
type Phase =
  | 'reading'
  | 'already'
  | 'starting'
  | 'sending'
  | 'installing'
  | 'checking'
  | 'opening'
  | 'opened'
  | 'error';

const STEPS: { phase: Phase; label: string }[] = [
  { phase: 'starting', label: 'Waking Android' },
  { phase: 'sending', label: 'Sending the app' },
  { phase: 'installing', label: 'Installing' },
  { phase: 'checking', label: 'Checking it worked' },
  { phase: 'opening', label: 'Opening' }
];
const ORDER: Phase[] = ['reading', 'starting', 'sending', 'installing', 'checking', 'opening', 'opened'];

export default function Installer({ file }: { file: string }) {
  const prefs = usePrefs();
  const [info, setInfo] = useState<ApkInfo>();
  const [phase, setPhase] = useState<Phase>('reading');
  const [percent, setPercent] = useState(0);
  const [error, setError] = useState<{ reason: string; message: string }>();
  const [showDetails, setShowDetails] = useState(false);
  const [fallen, setFallen] = useState(false);
  const run = useRef(0);

  const fail = useCallback((reason: string, message: string) => {
    setError({ reason, message });
    setPhase('error');
  }, []);

  const open = useCallback(
    async (pkg: string, id: number) => {
      setPhase('opening');
      try {
        await engine.launch(pkg);
        if (run.current !== id) return;
        setPhase('opened');
        if (prefs.closeAfterLaunch) setTimeout(() => windowControl('close'), 2600);
      } catch (e) {
        if (run.current === id) fail('launch', String((e as Error).message ?? e));
      }
    },
    [fail, prefs.closeAfterLaunch]
  );

  const install = useCallback(
    async (pkg: string | undefined) => {
      const id = ++run.current;
      setError(undefined);
      setFallen(false);
      setPercent(0);
      setPhase('starting');
      let done: string | undefined;
      await installApk(file, e => {
        if (run.current !== id) return;
        if (e.kind === 'stage') {
          if (e.stage === 'starting' || e.stage === 'sending' || e.stage === 'installing') setPhase(e.stage);
        } else if (e.kind === 'progress') {
          setPhase('sending');
          setPercent(e.percent);
        } else if (e.kind === 'done') {
          done = e.package || pkg;
        } else {
          fail(e.reason, e.message);
        }
      });
      if (run.current !== id || !done) return;
      // Trust, then verify: the app must be in Android's list before Kite says it's there.
      setPhase('checking');
      try {
        const apps = await engine.apps();
        if (!apps.some(a => a.package === done)) {
          fail('not-found', `Android says ${done} was installed, but it isn't in the app list.`);
          return;
        }
      } catch {
        // The list could not be read; the install itself reported success, so carry on.
      }
      await open(done, id);
    },
    [file, fail, open]
  );

  // First look at the file: what app is it, and is it already there?
  useEffect(() => {
    let live = true;
    engine
      .apkInfo(file)
      .then(i => {
        if (!live) return;
        setInfo(i);
        const same = i.installed && (i.install === 'reinstall' || i.install === 'downgrade');
        if (same) {
          setPhase('already');
          const id = ++run.current;
          setTimeout(() => run.current === id && open(i.package, id), 1400);
        } else if (i.install === 'signature-mismatch') {
          fail('signature-mismatch', `${i.label} is installed from a different source. Uninstall it first to install this copy.`);
        } else {
          install(i.package);
        }
      })
      .catch(e => live && fail('invalid-apk', String(e.message ?? e)));
    return () => {
      live = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [file]);

  const kiteMode: KiteMode =
    phase === 'error' ? 'fall' : phase === 'opened' ? 'soar' : phase === 'reading' || phase === 'already' ? 'float' : 'climb';
  const altitude =
    phase === 'starting' ? 0.25 : phase === 'sending' ? 0.3 + (percent / 100) * 0.4 : phase === 'installing' ? 0.75 : phase === 'checking' ? 0.82 : phase === 'opening' ? 0.9 : 0.45;
  const icon = apkIcon(info);
  const title = info?.label ?? fileName(file);
  const updating = info?.install === 'update';

  return (
    <div className="window">
      <Sky
        bank
        kite={
          <div className="absolute inset-x-0 top-[70px] h-[250px]">
            <KiteScene mode={kiteMode} altitude={altitude} className="h-full w-full" onFallen={() => setFallen(true)} />
          </div>
        }
      />
          {(
            <>
            <div data-tauri-drag-region className="absolute inset-x-0 top-0 z-20 flex h-[46px] items-start justify-between pl-4">
              <div data-tauri-drag-region className="brand mt-3.5">
                <img src="/app-icon.svg" className="h-5 w-5" alt="" />
                Kite
              </div>
              <button className="win-btn win-btn-close" onClick={() => windowControl('close')} aria-label="Close">
                <IconClose className="h-4 w-4" />
              </button>
            </div>
            <div className="pointer-events-none absolute inset-x-0 top-[38px] z-[5] flex justify-center">
              <ChromeText text={phase === 'error' ? 'Oops' : phase === 'opened' ? 'Ready' : phase === 'already' ? 'Opening' : 'Installing'} size={44} />
            </div>

            <div>
              <motion.div layout className="inst-card glass" initial={{ opacity: 0, y: 30 }} animate={{ opacity: 1, y: 0 }} transition={{ duration: 0.6, ease: [0.22, 1, 0.36, 1] }}>
                <div className="flex items-center gap-3">
                  <motion.div className="app-icon" style={icon ? undefined : { background: `linear-gradient(160deg, ${tileColor(info?.package ?? title)[0]}, ${tileColor(info?.package ?? title)[1]})` }}>
                    {icon ? <img src={icon} alt="" /> : <span>{title.slice(0, 1).toUpperCase()}</span>}
                  </motion.div>
                  <div className="min-w-0 flex-1">
                    <div className="truncate text-[15px] font-semibold">{title}</div>
                    <div className="truncate text-[12.5px]" style={{ color: 'var(--muted)' }}>
                      {[info?.version_name && `v${info.version_name}`, bytes(info?.total_size ?? info?.size), updating && 'Update']
                        .filter(Boolean)
                        .join(' · ') || fileName(file)}
                    </div>
                  </div>
                </div>

                <AnimatePresence mode="wait">
                  <motion.div
                    key={phase === 'error' ? 'error' : phase === 'opened' ? 'opened' : phase === 'already' ? 'already' : 'steps'}
                    initial={{ opacity: 0 }}
                    animate={{ opacity: 1 }}
                    exit={{ opacity: 0 }}
                    transition={{ duration: 0.15 }}
                    className="mt-4"
                  >
                    {phase === 'reading' && (
                      <div className="flex items-center gap-3 text-[13.5px] ">
                        <KiteLoader /> Reading the app…
                      </div>
                    )}

                    {phase === 'already' && (
                      <div>
                        <div className="flex items-center gap-3 text-[13.5px] ">
                          <KiteLoader /> Already installed. Opening it…
                        </div>
                        <button className="mt-3 text-[12.5px] font-semibold hover:underline" style={{ color: 'var(--accent)' }} data-x="" onClick={() => install(info?.package)}>
                          Install this copy again instead
                        </button>
                      </div>
                    )}

                    {!['reading', 'already', 'error', 'opened'].includes(phase) && (
                      <div>
                        <ol className="space-y-1.5">
                          {STEPS.map(s => {
                            const at = ORDER.indexOf(phase);
                            const me = ORDER.indexOf(s.phase);
                            const state = me < at ? 'done' : me === at ? 'now' : 'todo';
                            return (
                              <li key={s.phase} className="step" data-state={state}>
                                <span className="step-dot" />
                                <span className="flex-1">{s.label}</span>
                                {s.phase === 'sending' && state === 'now' && <span className="tabular-nums" style={{ color: "var(--muted)" }}>{percent}%</span>}
                              </li>
                            );
                          })}
                        </ol>
                        <div className="progress mt-3">
                          <motion.div
                            className="progress-fill"
                            animate={{ width: `${Math.round(altitude * 100)}%` }}
                            transition={{ duration: 0.3, ease: 'easeOut' }}
                          />
                        </div>
                      </div>
                    )}

                    {phase === 'opened' && (
                      <div>
                        <div className="text-[15px] font-semibold">{title} is installed</div>
                        <div className="mt-1 text-[12.5px]" style={{ color: 'var(--muted)' }}>Opened in its own window.</div>
                      </div>
                    )}

                    {phase === 'error' && error && (
                      <div>
                        <motion.div
                          initial={{ opacity: 0 }}
                          animate={{ opacity: fallen ? 1 : 0.0001 }}
                          className="text-[14px] font-semibold" style={{ color: '#f87171' }}
                        >
                          Couldn't install
                        </motion.div>
                        <div className="mt-1 text-[13.5px] text-white/75">{reasonText(error.reason)}</div>
                        {error.message && (
                          <button className="mt-2 text-[12px] hover:" onClick={() => setShowDetails(v => !v)}>
                            {showDetails ? 'Hide details' : 'Details'}
                          </button>
                        )}
                        <AnimatePresence>
                          {showDetails && (
                            <motion.pre
                              initial={{ height: 0, opacity: 0 }}
                              animate={{ height: 'auto', opacity: 1 }}
                              exit={{ height: 0, opacity: 0 }}
                              className="mt-2 max-h-24 overflow-auto whitespace-pre-wrap rounded-lg p-2 text-[11px]" style={{ background: 'var(--chip)', color: 'var(--muted)' }} data-x=""
                            >
                              {error.message}
                            </motion.pre>
                          )}
                        </AnimatePresence>
                        <div className="mt-4 flex gap-2">
                          <button className="btn btn-primary flex-1" onClick={() => install(info?.package)}>
                            <IconRefresh className="h-4 w-4" /> Try again
                          </button>
                          <button className="btn btn-glass glass" onClick={() => openPanel()}>
                            Open Kite
                          </button>
                        </div>
                      </div>
                    )}
                  </motion.div>
                </AnimatePresence>
              </motion.div>
            </div>
            </>
          )}
    </div>
  );
}
