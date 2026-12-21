import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { AnimatePresence, motion } from 'motion/react';
import KiteScene from '../components/KiteScene';
import Sky from '../components/Sky';
import ChromeText from '../components/ChromeText';
import { KiteLoader, Segmented, Toggle } from '../components/ui/controls';
import { IconClose, IconFull, IconGear, IconMax, IconMin, IconMore, IconPlay, IconPlus, IconPower, IconSearch, IconShortcut, IconTrash, IconUpload, IconWindow } from '../components/ui/icons';
import { dsaJson, LAUNCHER, blocker, imageDownload, installGraphicsPack, listDrives, engineDataFolder, plain, engine, type Drive, type ImageDownload, engineInstalled, openAndroid, iconSrc, inApp, openInstaller, pickApk, setupEngine, windowControl, type App, type SetupEvent, type Settings, type Status } from '../lib/dsa';
import { tileColor } from '../lib/tiles';
import Storefront from './Storefront';
import Stores from './Stores';
import { setPref, usePrefs, type Motion, type Sky as SkyPref } from '../lib/prefs';

type Tab = 'discover' | 'apps' | 'store' | 'settings';
const TAB_LABEL: Record<Tab, string> = { discover: 'KITE Store', apps: 'Library', store: 'Sources', settings: 'Settings' };

const STATE_TEXT: Record<string, { label: string; tone: string }> = {
  Active: { label: 'Android is running', tone: 'ok' },
  Dozing: { label: 'Android is running', tone: 'ok' },
  Frozen: { label: 'Android is resting', tone: 'idle' },
  Starting: { label: 'Starting Android…', tone: 'busy' },
  Stopping: { label: 'Stopping Android…', tone: 'busy' },
  Stopped: { label: 'Android is off', tone: 'idle' },
  Stalled: { label: 'Android is not responding', tone: 'bad' }
};

const ease = [0.22, 1, 0.36, 1] as const;

export default function Panel() {
  const [tab, setTab] = useState<Tab>('discover');
  const [status, setStatus] = useState<Status>();
  const [apps, setApps] = useState<App[]>();
  const [settings, setSettings] = useState<Settings>();
  const [toast, setToast] = useState<{ text: string; bad?: boolean }>();
  const [dragging, setDragging] = useState(false);
  // undefined while checking; false shows the "Get Android" setup in place of Start.
  const [hasEngine, setHasEngine] = useState<boolean>();
  // What the last Start said, when it failed: the graphics pack can be missing while Android still downloads.
  const [startError, setStartError] = useState<string>();

  const say = useCallback((text: string, bad = false) => {
    if (bad) text = plain(text);
    setToast({ text, bad });
    setTimeout(() => setToast(t => (t?.text === text ? undefined : t)), bad ? 6000 : 2600);
  }, []);

  useEffect(() => {
    if (!inApp) return;
    const off = import('@tauri-apps/api/event').then(({listen}) =>
      listen<string>('kite://core-error', event => say(event.payload, true))
    );
    return () => { void off.then(stop => stop()); };
  }, [say]);

  const refresh = useCallback(() => {
    engine
      .status()
      .then(s => {
        setStatus(s);
        setHasEngine(true);
      })
      .catch(() => {
        setStatus({ state: 'Stopped' });
        engineInstalled().then(setHasEngine).catch(() => setHasEngine(false));
      });
  }, []);
  const loadApps = useCallback(() => {
    engine.apps().then(setApps).catch(() => setApps([]));
  }, []);

  useEffect(() => {
    refresh();
    loadApps();
    engine.settings().then(setSettings).catch(() => {});
  }, [refresh, loadApps]);
  // Poll gently (every 3 s while Android downloads, to move the bar), and not while hidden.
  const downloading = !!imageDownload(status);
  useEffect(() => {
    const t = setInterval(() => !document.hidden && refresh(), downloading ? 3000 : 5000);
    return () => clearInterval(t);
  }, [refresh, downloading]);

  useEffect(() => {
    if (!inApp) return;
    let off: (() => void) | undefined;
    import('@tauri-apps/api/webview').then(async ({ getCurrentWebview }) => {
      off = await getCurrentWebview().onDragDropEvent(e => {
        if (e.payload.type === 'enter' || e.payload.type === 'over') setDragging(true);
        else if (e.payload.type === 'leave') setDragging(false);
        else if (e.payload.type === 'drop') {
          setDragging(false);
          e.payload.paths.forEach(p => openInstaller(p).catch(err => say(String(err), true)));
        }
      });
    });
    return () => off?.();
  }, [say]);

  const change = useCallback(
    async (name: string, value: string, patch: Partial<Settings>, okText: string) => {
      setSettings(s => (s ? { ...s, ...patch } : s));
      try {
        await engine.set(name, value);
        say(okText);
      } catch (e) {
        say(String((e as Error).message ?? e), true);
        engine.settings().then(setSettings).catch(() => {});
      }
    },
    [say]
  );

  // While the engine downloads its first Android image, try starting again every 30 s.
  const waitingForImage = blocker(status?.problem || status?.last_reason) === 'no-image' && status?.state === 'Stopped';
  useEffect(() => {
    if (!waitingForImage) return;
    const t = setInterval(() => {
      if (!document.hidden)
        engine
          .start()
          .then(() => setStartError(undefined))
          .catch(e => setStartError(String((e as Error).message ?? e)))
          .finally(refresh);
    }, 30000);
    return () => clearInterval(t);
  }, [waitingForImage, refresh]);

  const running = !!status && ['Active', 'Dozing', 'Frozen', 'Starting'].includes(status.state);
  const power = async () => {
    try {
      if (running) {
        setStatus({ state: 'Stopping' });
        await engine.stop();
      } else {
        setStatus({ state: 'Starting' });
        await engine.start();
        setStartError(undefined);
      }
    } catch (e) {
      const text = String((e as Error).message ?? e);
      setStartError(text);
      // The note under the buttons explains these two; a toast would only repeat it.
      if (!blocker(text) || blocker(text) === 'other') say(text, true);
    }
    refresh();
  };

  const [opening, setOpening] = useState<string>();
  const openPhone = async () => {
    if (opening) return;
    try {
      await openAndroid(!!apps?.some(a => a.package === LAUNCHER), setOpening);
      loadApps();
      refresh();
    } catch (e) {
      say(String((e as Error).message ?? e), true);
    }
    setOpening(undefined);
  };

  useEffect(() => {
    window.addEventListener('focus', loadApps);
    return () => window.removeEventListener('focus', loadApps);
  }, [loadApps]);

  const addApp = async () => {
    const file = await pickApk();
    if (file) openInstaller(file).catch(e => say(String(e), true));
  };

  return (
    <div className="window">
      {tab === 'discover' ? <Storefront apps={apps ?? []} status={status} hasEngine={hasEngine}
        onLibrary={() => setTab('apps')} onSources={() => setTab('store')} onSettings={() => setTab('settings')}
        onImport={addApp} say={say} /> : <>
      <Sky
        kite={
          <div className="absolute right-[2%] top-[40px] h-[330px] w-[52%]" style={{ opacity: tab === 'apps' ? 1 : 0.55, transition: 'opacity .6s' }}>
            <KiteScene mode={status?.state === 'Stalled' ? 'fall' : 'float'} altitude={running ? 0.72 : 0.42} className="h-full w-full" />
          </div>
        }
      />

      <header data-tauri-drag-region className="topbar">
        <div data-tauri-drag-region className="brand">
          <img src="/app-icon.svg" className="h-[22px] w-[22px] rounded-[6px]" alt="" />
          Kite
        </div>
        <nav className="tabs glass" role="tablist">
          {(['discover', 'apps', 'store', 'settings'] as Tab[]).map(t => (
            <button key={t} role="tab" aria-selected={tab === t} className="tab" onClick={() => setTab(t)}>
              {tab === t && <motion.span layoutId="tab-pill" className="tab-pill" transition={{ duration: 0.35, ease }} />}
              <span className="relative">{TAB_LABEL[t]}</span>
            </button>
          ))}
        </nav>
        <div className="win-btns">
          <button className="win-btn" onClick={() => windowControl('minimize')} aria-label="Minimize"><IconMin className="h-4 w-4" /></button>
          <button className="win-btn" onClick={() => windowControl('maximize')} aria-label="Maximize"><IconMax className="h-3.5 w-3.5" /></button>
          <button className="win-btn win-btn-close" onClick={() => windowControl('close')} aria-label="Close"><IconClose className="h-4 w-4" /></button>
        </div>
      </header>

      <div className="relative z-10 flex h-[calc(100%-52px)] flex-col">
        <AnimatePresence mode="wait" initial={false}>
          {tab === 'apps' ? (
            <motion.div
              key="apps"
              className="flex min-h-0 flex-1 flex-col"
              initial={{ opacity: 0, y: 12 }}
              animate={{ opacity: 1, y: 0 }}
              exit={{ opacity: 0, y: -8 }}
              transition={{ duration: 0.3, ease }}
            >
              {hasEngine === false ? (
                <GetAndroid
                  done={() => {
                    setHasEngine(true);
                    setStatus({ state: 'Starting' });
                    engine.start().catch(e => say(String((e as Error).message ?? e), true)).finally(refresh);
                    loadApps();
                  }}
                />
              ) : (
                <Hero status={status} startError={startError} running={running} power={power} addApp={addApp} openPhone={openPhone} opening={opening} />
              )}
              <AppsSheet apps={apps} reload={loadApps} say={say} addApp={addApp} />
            </motion.div>
          ) : tab === 'store' ? (
            <motion.div
              key="store"
              className="flex min-h-0 flex-1 flex-col px-[18px] pb-[18px]"
              initial={{ opacity: 0, y: 12 }}
              animate={{ opacity: 1, y: 0 }}
              exit={{ opacity: 0, y: -8 }}
              transition={{ duration: 0.3, ease }}
            >
              <Stores say={say} reloadApps={loadApps} />
            </motion.div>
          ) : (
            <motion.div
              key="settings"
              className="flex min-h-0 flex-1 flex-col px-[18px] pb-[18px]"
              initial={{ opacity: 0, y: 12 }}
              animate={{ opacity: 1, y: 0 }}
              exit={{ opacity: 0, y: -8 }}
              transition={{ duration: 0.3, ease }}
            >
              <SettingsSheet settings={settings} change={change} />
            </motion.div>
          )}
        </AnimatePresence>
      </div>

      </>}
      <AnimatePresence>
        {dragging && (
          <motion.div className="drop-overlay" initial={{ opacity: 0 }} animate={{ opacity: 1 }} exit={{ opacity: 0 }} transition={{ duration: 0.2 }}>
            <motion.div className="drop-target glass" initial={{ scale: 0.94 }} animate={{ scale: 1 }} transition={{ duration: 0.3, ease }}>
              <IconUpload className="h-9 w-9" style={{ color: 'var(--accent)' }} />
              <div className="mt-3 text-[16px] font-bold">Drop to install</div>
            </motion.div>
          </motion.div>
        )}
      </AnimatePresence>

      <AnimatePresence>
        {toast && (
          <motion.div
            className="toast glass"
            data-bad={toast.bad}
            initial={{ opacity: 0, y: 14 }}
            animate={{ opacity: 1, y: 0 }}
            exit={{ opacity: 0, y: 8 }}
            transition={{ duration: 0.28, ease }}
          >
            <i />
            {toast.text}
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}

const SETUP_TEXT: Record<string, string> = {
  finding: 'Finding the latest Android engine…',
  downloading: 'Downloading the Android engine…',
  checking: 'Checking the download…',
  installing: 'Installing. Click Yes if Windows asks.'
};

function GetAndroid({ done }: { done: () => void }) {
  const [step, setStep] = useState<SetupEvent>();
  const [stage, setStage] = useState<string>();
  const [progress, setProgress] = useState<{ percent: number; done_mb: number; total_mb: number }>();
  const busy = !!stage && step?.kind !== 'error' && step?.kind !== 'done';
  const restart = step?.kind === 'done' && step.restart;

  const [drives, setDrives] = useState<Drive[]>();
  const [drive, setDrive] = useState<string>();
  useEffect(() => {
    listDrives().then(list => {
      setDrives(list);
      // C: unless it is short of room (Android needs about 3 GB with updates), then the roomiest.
      const c = list.find(d => d.letter.toUpperCase() === 'C:');
      const roomiest = [...list].sort((a, b) => b.free_gb - a.free_gb)[0];
      setDrive((c && c.free_gb >= 8 ? c : roomiest ?? c)?.letter);
    });
  }, []);

  const go = async () => {
    setStep(undefined);
    setProgress(undefined);
    setStage('finding');
    const chosen = drive && drive.toUpperCase() !== 'C:' ? drive : undefined;
    await setupEngine(e => {
      setStep(e);
      if (e.kind === 'stage') setStage(e.stage);
      else if (e.kind === 'progress') setProgress(e);
      else if (e.kind === 'done' && !e.restart) done();
    }, chosen);
  };

  const line =
    step?.kind === 'error'
      ? step.message
      : restart
        ? 'Installed. Restart your PC to turn on virtualization, then open Kite again.'
        : stage
          ? SETUP_TEXT[stage] ?? 'Working…'
          : 'Android is not on this PC yet. One click downloads it, then Android downloads its own system the first time it starts.';

  return (
    <section className="hero">
      <motion.div initial={{ opacity: 0, y: 14 }} animate={{ opacity: 1, y: 0 }} transition={{ duration: 0.7, ease }}>
        <ChromeText text="KITE" size={78} />
      </motion.div>
      <p className="hero-sub" style={step?.kind === 'error' ? { color: '#ef4444' } : undefined}>
        {line}
      </p>
      <div className="mt-4 flex items-center gap-2.5">
        {!restart && (
          <button className="btn btn-big btn-primary" onClick={go} disabled={busy}>
            {busy ? <KiteLoader /> : <IconPower className="h-[18px] w-[18px]" />}
            {step?.kind === 'error' ? 'Try again' : 'Get Android'}
          </button>
        )}
      </div>
      {busy && stage === 'downloading' && progress && (
        <div className="hero-note glass flex-col !items-stretch !gap-2">
          <div className="flex justify-between text-[13px] font-bold tabular-nums">
            <span>Downloading the engine</span>
            <span>{progress.percent}%</span>
          </div>
          <div className="bar">
            <div className="bar-fill" style={{ transform: `scaleX(${Math.max(0.01, progress.percent / 100)})` }} />
          </div>
          <div className="text-[12px] tabular-nums" style={{ color: 'var(--muted)' }}>
            {progress.done_mb.toFixed(0)} of {progress.total_mb.toFixed(0)} MB
          </div>
        </div>
      )}
      {!busy && !restart && drives && drives.length > 0 && (
        <div className="mt-3 flex flex-wrap items-center gap-2">
          <span className="text-[13px] font-semibold" style={{ color: 'var(--text)' }}>
            Put Android on
          </span>
          {drives.map(d => (
            <button
              key={d.letter}
              className={`drive-pill glass ${drive === d.letter ? 'on' : ''}`}
              onClick={() => setDrive(d.letter)}
              title={`${d.free_gb.toFixed(0)} GB free of ${d.size_gb.toFixed(0)} GB`}
            >
              <b>{d.letter}</b> {d.free_gb < 10 ? d.free_gb.toFixed(1) : d.free_gb.toFixed(0)} GB free
            </button>
          ))}
          <span className="text-[12px]" style={{ color: 'var(--muted)' }}>
            Needs about 3 GB.
          </span>
        </div>
      )}
    </section>
  );
}

function Hero({
  status,
  startError,
  running,
  power,
  addApp,
  openPhone,
  opening
}: {
  status?: Status;
  startError?: string;
  running: boolean;
  power: () => void;
  addApp: () => void;
  openPhone: () => void;
  opening?: string;
}) {
  const state = status ? STATE_TEXT[status.state] ?? STATE_TEXT.Stopped : undefined;
  const busy = status?.state === 'Starting' || status?.state === 'Stopping';
  return (
    <section className="hero">
      <motion.div initial={{ opacity: 0, y: 14 }} animate={{ opacity: 1, y: 0 }} transition={{ duration: 0.7, ease }}>
        <ChromeText text="KITE" size={78} />
      </motion.div>
      <motion.p className="hero-sub" initial={{ opacity: 0 }} animate={{ opacity: 1 }} transition={{ duration: 0.6, delay: 0.15 }}>
        Android apps on your PC, light as air.
      </motion.p>
      <motion.div
        className="mt-4 flex items-center gap-2.5"
        initial={{ opacity: 0, y: 8 }}
        animate={{ opacity: 1, y: 0 }}
        transition={{ duration: 0.5, delay: 0.25, ease }}
      >
        <button className={`btn btn-big ${running ? 'btn-glass glass' : 'btn-primary'}`} onClick={power} disabled={busy}>
          {busy ? <KiteLoader /> : <IconPower className="h-[18px] w-[18px]" />}
          {running ? 'Stop' : 'Start Android'}
        </button>
        <button className="btn btn-big btn-glass glass" onClick={openPhone} disabled={!!opening} title="The whole Android screen, with all your apps">
          {opening ? <KiteLoader /> : <IconWindow className="h-[18px] w-[18px]" />} Open Android
        </button>
        <button className="btn btn-big btn-glass glass" onClick={addApp}>
          <IconPlus className="h-[18px] w-[18px]" /> Add app
        </button>
        <span className="status-chip glass" data-tone={state?.tone ?? 'idle'}>
          <i />
          {state?.label ?? 'Checking…'}
        </span>
      </motion.div>
      {opening ? (
        <p className="hero-sub mt-2" style={{ fontSize: 13 }}>
          {opening}
        </p>
      ) : (
        !running && <Notes status={status} startError={startError} />
      )}
    </section>
  );
}

/** Why Android isn't running yet: the download with its progress, then what blocks the start. */
function Notes({ status, startError }: { status?: Status; startError?: string }) {
  const reason = status?.problem || status?.last_reason || undefined;
  const download = imageDownload(status);
  const graphics = blocker(startError) === 'graphics' || blocker(reason) === 'graphics';
  const waiting = !download && (blocker(reason) === 'no-image' || blocker(startError) === 'no-image');
  const other = [reason, startError].find(r => r && blocker(r) === 'other');
  return (
    <>
      {download ? <DownloadNote d={download} /> : waiting ? (
        <div className="hero-note glass">
          <KiteLoader />
          <div className="text-[13px] font-semibold">Getting Android ready to download…</div>
        </div>
      ) : null}
      {graphics ? <GraphicsNote /> : other && !download && !waiting ? (
        <div className="hero-note glass" title={other}>
          <div className="hero-note-text text-[13px] font-medium">{plain(other)}</div>
        </div>
      ) : null}
    </>
  );
}

const mb = (gb: number) => (gb >= 1 ? `${gb.toFixed(2)} GB` : `${Math.round(gb * 1000)} MB`);

/** Android's first download: a bar, how much is done, the speed and the time left. */
function DownloadNote({ d }: { d: ImageDownload }) {
  const last = useRef<{ gb: number; t: number } | undefined>(undefined);
  const [speed, setSpeed] = useState<number>(); // MB/s, smoothed
  useEffect(() => {
    const now = Date.now();
    const prev = last.current;
    if (prev && d.doneGb > prev.gb && now > prev.t) {
      const s = ((d.doneGb - prev.gb) * 1000) / ((now - prev.t) / 1000);
      setSpeed(v => (v === undefined ? s : v * 0.7 + s * 0.3));
    }
    if (!prev || d.doneGb !== prev.gb) last.current = { gb: d.doneGb, t: now };
  }, [d.doneGb]);
  const left = speed && speed > 0 ? ((d.totalGb - d.doneGb) * 1000) / speed : undefined;
  const eta = left === undefined ? '' : left < 60 ? 'under a minute left' : `about ${Math.round(left / 60)} min left`;
  return (
    <div className="hero-note glass flex-col !items-stretch !gap-2">
      <div className="flex items-baseline justify-between gap-3">
        <div className="text-[13.5px] font-bold">Downloading Android {d.version.split('.')[0]}</div>
        <div className="text-[13px] font-bold tabular-nums">{d.percent}%</div>
      </div>
      <div className="bar">
        <div className="bar-fill" style={{ transform: `scaleX(${Math.max(0.01, d.percent / 100)})` }} />
      </div>
      <div className="flex justify-between gap-3 text-[12px] tabular-nums" style={{ color: 'var(--muted)' }}>
        <span>
          {mb(d.doneGb)} of {mb(d.totalGb)}
          {speed ? ` · ${speed.toFixed(1)} MB/s` : ''}
        </span>
        <span>{eta || 'One time only. Kite starts Android when it is done.'}</span>
      </div>
    </div>
  );
}

/** The free graphics pack, with a button that installs it. */
function GraphicsNote() {
  const [step, setStep] = useState<'idle' | 'busy' | 'installed' | 'store'>('idle');
  return (
    <motion.div className="hero-note glass" initial={{ opacity: 0, y: 6 }} animate={{ opacity: 1, y: 0 }} transition={{ duration: 0.35, ease }}>
      <div className="min-w-0 flex-1">
        <div className="text-[13.5px] font-bold">AndroidLite graphics failed</div>
        <div className="mt-0.5 text-[12.5px] leading-snug" style={{ color: 'var(--muted)' }}>
          {step === 'installed'
            ? 'Pack installed or already available. Check Settings → Graphics report before retrying.'
            : step === 'store'
              ? 'Click Get in the Microsoft Store, then sign out of Windows and back in.'
              : "Check Settings → Graphics report first. The optional pack may help if native Vulkan is unavailable. CPU rendering can be slow."}
        </div>
      </div>
      {(step === 'idle' || step === 'busy') && (
        <button
          className="btn btn-primary shrink-0"
          disabled={step === 'busy'}
          onClick={async () => {
            setStep('busy');
            setStep(await installGraphicsPack());
          }}
        >
          {step === 'busy' ? <><KiteLoader /> Installing</> : 'Install pack'}
        </button>
      )}
    </motion.div>
  );
}

function AppIcon({ app }: { app: App }) {
  const src = iconSrc(app.icon_png);
  const [a, b] = tileColor(app.package);
  return (
    <div className="app-icon" style={src ? undefined : { background: `linear-gradient(160deg, ${a}, ${b})` }}>
      {src ? <img src={src} alt="" /> : <span>{app.label.slice(0, 1).toUpperCase()}</span>}
    </div>
  );
}

function AppsSheet({ apps, reload, say, addApp }: { apps?: App[]; reload: () => void; say: (t: string, bad?: boolean) => void; addApp: () => void }) {
  const [query, setQuery] = useState('');
  const [opening, setOpening] = useState<string>();
  const [confirm, setConfirm] = useState<string>();
  const [menu, setMenu] = useState<string>();
  useEffect(() => {
    if (!menu) return;
    const close = () => (setMenu(undefined), setConfirm(undefined));
    window.addEventListener('click', close);
    return () => window.removeEventListener('click', close);
  }, [menu]);
  const act = async (_a: App, run: () => Promise<void>, ok: string) => {
    setMenu(undefined);
    try {
      await run();
      say(ok);
    } catch (e) {
      say(String((e as Error).message ?? e), true);
    }
  };
  const shown = useMemo(() => (apps ?? []).filter(a => (a.label + a.package).toLowerCase().includes(query.toLowerCase())), [apps, query]);

  const launch = async (a: App) => {
    setOpening(a.package);
    try {
      await engine.launch(a.package);
      say(`${a.label} is open`);
    } catch (e) {
      say(String((e as Error).message ?? e), true);
    }
    setOpening(undefined);
  };
  const remove = async (a: App) => {
    setConfirm(undefined);
    try {
      await engine.uninstall(a.package);
      say(`${a.label} removed`);
      reload();
    } catch (e) {
      say(String((e as Error).message ?? e), true);
    }
  };

  return (
    <motion.section
      className="sheet glass mx-[18px] mb-[18px] mt-5 flex-1"
      initial={{ opacity: 0, y: 24 }}
      animate={{ opacity: 1, y: 0 }}
      transition={{ duration: 0.6, delay: 0.2, ease }}
    >
      <div className="sheet-head">
        <div className="sheet-title">Your apps</div>
        {apps && <span className="text-[12.5px] font-semibold" style={{ color: 'var(--faint)' }}>{apps.length}</span>}
        <label className="search ml-auto">
          <IconSearch className="h-4 w-4" style={{ color: 'var(--faint)' }} />
          <input value={query} onChange={e => setQuery(e.target.value)} placeholder="Search" />
        </label>
      </div>
      <div className="sheet-body">
        {!apps ? (
          <div className="app-grid" aria-label="Loading your apps">
            {Array.from({ length: 8 }, (_, i) => (
              <div key={i} className="app">
                <div className="skel skel-icon" />
                <div className="skel skel-line" />
              </div>
            ))}
          </div>
        ) : (
          <div className="app-grid">
            {shown.map((a, i) => (
              <motion.div
                key={a.package}
                className="app"
                initial={{ opacity: 0, y: 10 }}
                animate={{ opacity: 1, y: 0 }}
                transition={{ duration: 0.35, delay: 0.25 + Math.min(i, 14) * 0.03, ease }}
              >
                <button className="flex w-full flex-col items-center" onClick={() => launch(a)} onContextMenu={e => (e.preventDefault(), e.stopPropagation(), setConfirm(undefined), setMenu(a.package))} title={`Open ${a.label}`}>
                  <div className="relative">
                    <AppIcon app={a} />
                    {opening === a.package && (
                      <span className="absolute inset-0 grid place-items-center rounded-[15px] bg-black/35 text-white"><KiteLoader /></span>
                    )}
                  </div>
                  <div className="app-name">{a.label}</div>
                  <div className="app-ver">{a.version_name ? `v${a.version_name}` : ' '}</div>
                </button>
                <div className="app-menu" data-open={menu === a.package}>
                  <button
                    className="mini-btn"
                    onClick={e => (e.stopPropagation(), setConfirm(undefined), setMenu(menu === a.package ? undefined : a.package))}
                    aria-label={`More for ${a.label}`}
                  >
                    <IconMore className="h-4 w-4" />
                  </button>
                </div>
                {menu === a.package && (
                  <div className="app-pop glass" onClick={e => e.stopPropagation()}>
                    <button onClick={() => (setMenu(undefined), launch(a))}><IconPlay className="h-4 w-4" /> Open</button>
                    <button onClick={() => act(a, () => engine.shortcut(a.package), `${a.label} is on your desktop`)}><IconShortcut className="h-4 w-4" /> Desktop shortcut</button>
                    <button onClick={() => act(a, () => engine.appSettings(a.package), `${a.label} settings opened`)}><IconGear className="h-4 w-4" /> App settings</button>
                    {confirm === a.package ? (
                      <button className="pop-danger" onClick={() => (setMenu(undefined), remove(a))}><IconTrash className="h-4 w-4" /> Sure? Remove</button>
                    ) : (
                      <button className="pop-danger" onClick={() => setConfirm(a.package)}><IconTrash className="h-4 w-4" /> Remove</button>
                    )}
                  </div>
                )}
              </motion.div>
            ))}
            {!query && (
              <motion.button
                className="app app-add"
                onClick={addApp}
                initial={{ opacity: 0 }}
                animate={{ opacity: 1 }}
                transition={{ duration: 0.35, delay: 0.3 + Math.min(shown.length, 14) * 0.03 }}
              >
                <div className="app-icon"><IconPlus className="h-6 w-6" /></div>
                <div className="app-name" style={{ color: 'var(--accent)' }}>Add app</div>
                <div className="app-ver">or drop an APK</div>
              </motion.button>
            )}
            {query && shown.length === 0 && <div className="col-span-full p-4 text-[13px]" style={{ color: 'var(--muted)' }}>No app called “{query}”.</div>}
          </div>
        )}
      </div>
    </motion.section>
  );
}

function Row({ title, hint, children }: { title: string; hint?: string; children: React.ReactNode }) {
  return (
    <div className="setting-row">
      <div className="min-w-0">
        <div className="text-[13.5px] font-semibold">{title}</div>
        {hint && <div className="mt-0.5 text-[12.5px] leading-snug" style={{ color: 'var(--muted)' }}>{hint}</div>}
      </div>
      <div className="shrink-0">{children}</div>
    </div>
  );
}

const MEMORY: { value: string; label: string; mb: number }[] = [
  { value: 'auto', label: 'Auto', mb: 0 },
  { value: '1024', label: '1 GB', mb: 1024 },
  { value: '1536', label: '1.5 GB', mb: 1536 },
  { value: '2048', label: '2 GB', mb: 2048 },
  { value: '3072', label: '3 GB', mb: 3072 }
];

function SettingsSheet({ settings: s, change }: { settings?: Settings; change: (n: string, v: string, p: Partial<Settings>, ok: string) => void }) {
  const p = usePrefs();
  const onOff = (v: boolean) => (v ? 'on' : 'off');
  return (
    <section className="sheet glass mt-5 flex-1">
      <div className="sheet-body pt-2">
        <GraphicsReport/>
        {s?.vulkan_driver && <Row title="AndroidLite renderer" hint="Restart Android after changing this. Dozen translates Vulkan to Direct3D 12.">
          <Segmented<'auto'|'native'|'dozen'> id="renderer" value={s.vulkan_driver}
            onChange={v=>change('vulkan-driver',v,{vulkan_driver:v},'Restart Android to apply')}
            options={[{value:'auto',label:'Auto'},{value:'native',label:'Native'},{value:'dozen',label:'Dozen'}]}/>
        </Row>}
        <Group title="Look">
          <Row title="Sky" hint="Auto follows the time: day, sunset, then the moon comes out.">
            <Segmented<SkyPref>
              id="sky"
              value={p.sky}
              onChange={v => setPref('sky', v)}
              options={[
                { value: 'auto', label: 'Auto' },
                { value: 'day', label: 'Day' },
                { value: 'dusk', label: 'Sunset' },
                { value: 'night', label: 'Night' }
              ]}
            />
          </Row>
          <Row title="Animations" hint="Light and Off use even less CPU.">
            <Segmented<Motion>
              id="motion"
              value={p.motion}
              onChange={v => setPref('motion', v)}
              options={[
                { value: 'full', label: 'Smooth' },
                { value: 'reduced', label: 'Light' },
                { value: 'off', label: 'Off' }
              ]}
            />
          </Row>
        </Group>

        {!s ? (
          <div className="flex items-center gap-3 p-4" style={{ color: 'var(--muted)' }}><KiteLoader /> Reading Android settings…</div>
        ) : (
          <>
            <Group title="Apps">
              <Row title="Open apps in" hint="Windows you can resize, or the whole screen for games.">
                <Segmented
                  id="mode"
                  value={s.app_fullscreen === 'screen' ? 'screen' : 'window'}
                  onChange={v => {
                    change('app-fullscreen', v, { app_fullscreen: v }, v === 'screen' ? 'Apps open full screen' : 'Apps open in windows');
                    change('app-immersive', v, {}, v === 'screen' ? 'Apps open full screen' : 'Apps open in windows');
                  }}
                  options={[
                    { value: 'window', label: 'Window', icon: <IconWindow className="h-4 w-4" /> },
                    { value: 'screen', label: 'Full screen', icon: <IconFull className="h-4 w-4" /> }
                  ]}
                />
              </Row>
              <Row title="Copy and paste" hint="Copy on Windows, paste in Android, and back.">
                <Toggle label="Copy and paste" on={s.clipboard} onChange={v => change('clipboard', onOff(v), { clipboard: v }, v ? 'Copy and paste on' : 'Copy and paste off')} />
              </Row>
              <Row title="Share my files" hint="Android can see Downloads, Pictures and Documents.">
                <Toggle label="Share files" on={!!s.file_sharing} onChange={v => change('file-sharing', onOff(v), { file_sharing: v }, v ? 'Files shared' : 'Files not shared')} />
              </Row>
              <Row title="Phone-only apps" hint="Runs ARM apps through a translator. A bit slower.">
                <Toggle label="ARM apps" on={s.arm_translation} onChange={v => change('arm-translation', onOff(v), { arm_translation: v }, v ? 'Phone-only apps on' : 'Phone-only apps off')} />
              </Row>
              <Row title="Close the installer after the app opens">
                <Toggle label="Close installer" on={p.closeAfterLaunch} onChange={v => setPref('closeAfterLaunch', v)} />
              </Row>
            </Group>

            <Group title="Speed">
              <Row title="Speed mode" hint="Lite for 2–4 GB PCs. Fast gives Android more room and never pauses it.">
                <Segmented
                  id="profile"
                  value={!s.freeze ? 'fast' : s.memory_limit_mb === 1024 ? 'lite' : 'balanced'}
                  onChange={v => {
                    if (v === 'lite') {
                      change('memory-limit', '1024', { memory_limit_mb: 1024 }, 'Lite mode, from next start');
                      change('freeze', 'on', { freeze: true }, 'Lite mode, from next start');
                      setPref('motion', 'reduced');
                    } else if (v === 'balanced') {
                      change('memory-limit', 'auto', { memory_limit_mb: 0 }, 'Balanced mode, from next start');
                      change('freeze', 'on', { freeze: true }, 'Balanced mode, from next start');
                    } else {
                      change('memory-limit', 'auto', { memory_limit_mb: 0 }, 'Fast mode, from next start');
                      change('freeze', 'off', { freeze: false }, 'Fast mode, from next start');
                    }
                  }}
                  options={[
                    { value: 'lite', label: 'Lite' },
                    { value: 'balanced', label: 'Balanced' },
                    { value: 'fast', label: 'Fast' }
                  ]}
                />
              </Row>
              <Row title="Memory for Android" hint="Auto fits your PC. On 2–4 GB PCs keep Auto or 1 GB.">
                <Segmented
                  id="mem"
                  value={MEMORY.find(m => m.mb === s.memory_limit_mb)?.value ?? 'auto'}
                  onChange={v => {
                    const m = MEMORY.find(x => x.value === v)!;
                    change('memory-limit', v, { memory_limit_mb: m.mb }, `Memory ${m.label}, from next start`);
                  }}
                  options={MEMORY.map(m => ({ value: m.value, label: m.label }))}
                />
              </Row>
              <Row title="Rest when idle" hint="Pauses Android when no app is open, so your PC stays quick.">
                <Toggle label="Rest when idle" on={s.freeze} onChange={v => change('freeze', onOff(v), { freeze: v }, v ? 'Android rests when idle' : 'Android stays awake')} />
              </Row>
            </Group>

            <StorageGroup />

            <Group title="Developers">
              <Row title="adb" hint={s.developer_mode ? `adb connect ${s.adb_address ?? '127.0.0.1:58526'}` : 'Lets adb and Android Studio reach Android.'}>
                <Toggle label="adb" on={s.developer_mode} onChange={v => change('developer-mode', onOff(v), { developer_mode: v }, v ? 'adb on' : 'adb off')} />
              </Row>
            </Group>
          </>
        )}
      </div>
    </section>
  );
}

/** Where Android's files are, and how to put them on another drive. */
function StorageGroup() {
  const [folder, setFolder] = useState<string>();
  useEffect(() => {
    engineDataFolder().then(setFolder);
  }, []);
  return (
    <Group title="Storage">
      <Row
        title="Android system"
        hint="To move it to another drive: uninstall “Desktop Subsystem for Android” in Windows Settings › Apps (your apps and their data stay), then click Get Android and pick the drive."
      >
        <span className="text-[12.5px] font-semibold tabular-nums" style={{ color: 'var(--muted)' }}>
          {folder ?? '…'}
        </span>
      </Row>
    </Group>
  );
}

function Group({ title, children }: { title: string; children: React.ReactNode }) {
  return (
    <div className="group">
      <div className="group-title">{title}</div>
      <div className="group-card">{children}</div>
    </div>
  );
}

type Plan = {outcome:string;reason:string};
type Graphics = {auto:Plan; native:Plan; dozen:Plan; loader_failure?:string; compatibility_pack?:string};
function GraphicsReport(){
  const [data,setData]=useState<Graphics>();
  const [message,setMessage]=useState('');
  const [busy,setBusy]=useState(false);
  async function check(){
    setBusy(true); setMessage('');setData(undefined);
    try {
      if(!inApp) throw new Error('Graphics detection needs the Windows build.');
      const {vulkan}=await dsaJson<{vulkan?:Graphics}>(['gpus']);
      if(!vulkan?.auto || !vulkan.native || !vulkan.dozen) throw new Error('No graphics report available from this engine version.');
      setData(vulkan);
    } catch(e){setMessage(e instanceof Error ? e.message : String(e));}
    finally {setBusy(false);}
  }
  return <Group title="Graphics report">
    <Row title="AndroidLite" hint="Check available renderers without starting Android.">
      <button className="btn btn-glass glass" disabled={busy} onClick={check}>{busy?'Checking…':'Check graphics'}</button>
    </Row>
    {message && <p className="p-3" role="status">{message}</p>}
    {data && <div className="p-3 select-text text-sm" role="status">
      <p>Compatibility pack {data.compatibility_pack?'detected':'not detected'}</p>
      {data.loader_failure && <p>{data.loader_failure}</p>}
      {(['auto','native','dozen'] as const).map(k=><p className="mt-2" key={k}><b>{k} · {data[k].outcome}</b> {data[k].reason}</p>)}
      {data.auto.outcome==='dozen-cpu' && <p>Auto uses the CPU. Games may run slowly.</p>}
    </div>}
  </Group>;
}
