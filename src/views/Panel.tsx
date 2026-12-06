import { useCallback, useEffect, useMemo, useState } from 'react';
import { AnimatePresence, motion } from 'motion/react';
import KiteScene from '../components/KiteScene';
import Sky from '../components/Sky';
import ChromeText from '../components/ChromeText';
import { KiteLoader, Segmented, Toggle } from '../components/ui/controls';
import { IconClose, IconFull, IconGear, IconMax, IconMin, IconMore, IconPlay, IconPlus, IconPower, IconSearch, IconShortcut, IconTrash, IconUpload, IconWindow } from '../components/ui/icons';
import { LAUNCHER, blocker, installGraphicsPack, plain, engine, engineInstalled, openAndroid, iconSrc, inApp, openInstaller, pickApk, setupEngine, windowControl, type App, type SetupEvent, type Settings, type Status } from '../lib/dsa';
import { tileColor } from '../lib/tiles';
import Stores from './Stores';
import { setPref, usePrefs, type Motion, type Sky as SkyPref } from '../lib/prefs';

type Tab = 'apps' | 'store' | 'settings';
const TAB_LABEL: Record<Tab, string> = { apps: 'Apps', store: 'Get apps', settings: 'Settings' };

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
  const [tab, setTab] = useState<Tab>('apps');
  const [status, setStatus] = useState<Status>();
  const [apps, setApps] = useState<App[]>();
  const [settings, setSettings] = useState<Settings>();
  const [toast, setToast] = useState<{ text: string; bad?: boolean }>();
  const [dragging, setDragging] = useState(false);
  // undefined while checking; false shows the "Get Android" setup in place of Start.
  const [hasEngine, setHasEngine] = useState<boolean>();

  const say = useCallback((text: string, bad = false) => {
    setToast({ text, bad });
    setTimeout(() => setToast(t => (t?.text === text ? undefined : t)), 2600);
  }, []);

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
    // Poll gently, and not at all while the window is hidden.
    const t = setInterval(() => !document.hidden && refresh(), 5000);
    return () => clearInterval(t);
  }, [refresh, loadApps]);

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
      if (!document.hidden) engine.start().catch(() => {}).finally(refresh);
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
      }
    } catch (e) {
      say(String((e as Error).message ?? e), true);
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

  const addApp = async () => {
    const file = await pickApk();
    if (file) openInstaller(file).catch(e => say(String(e), true));
  };

  return (
    <div className="window">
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
          {(['apps', 'store', 'settings'] as Tab[]).map(t => (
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
                <Hero status={status} running={running} power={power} addApp={addApp} openPhone={openPhone} opening={opening} />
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

  const go = async () => {
    setStep(undefined);
    setProgress(undefined);
    setStage('finding');
    await setupEngine(e => {
      setStep(e);
      if (e.kind === 'stage') setStage(e.stage);
      else if (e.kind === 'progress') setProgress(e);
      else if (e.kind === 'done' && !e.restart) done();
    });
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
        {busy && stage === 'downloading' && progress && (
          <span className="status-chip glass" data-tone="busy">
            <i />
            {progress.percent}% · {progress.done_mb.toFixed(0)} of {progress.total_mb.toFixed(0)} MB
          </span>
        )}
      </div>
    </section>
  );
}

function Hero({
  status,
  running,
  power,
  addApp,
  openPhone,
  opening
}: {
  status?: Status;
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
        status?.state !== 'Active' && (status?.problem || status?.last_reason) && <BlockerNote reason={(status?.problem || status?.last_reason)!} />
      )}
    </section>
  );
}

/** Why Android won't start, in plain words, with the fix as a button when Kite has one. */
function BlockerNote({ reason }: { reason: string }) {
  const kind = blocker(reason);
  const [step, setStep] = useState<'idle' | 'busy' | 'installed' | 'store'>('idle');
  if (kind === 'graphics') {
    return (
      <motion.div className="hero-note glass" initial={{ opacity: 0, y: 6 }} animate={{ opacity: 1, y: 0 }} transition={{ duration: 0.35, ease }}>
        <div className="min-w-0 flex-1">
          <div className="text-[13.5px] font-bold">Your PC needs a free graphics pack</div>
          <div className="mt-0.5 text-[12.5px] leading-snug" style={{ color: 'var(--muted)' }}>
            {step === 'installed'
              ? 'Installed. Sign out of Windows and back in, then click Start Android.'
              : step === 'store'
                ? 'Click Get in the Microsoft Store, then sign out of Windows and back in.'
                : "Your graphics driver can't draw Android yet. Microsoft's Vulkan Compatibility Pack fixes it (works even without a graphics card)."}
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
  if (kind === 'no-image') {
    return (
      <div className="hero-note glass">
        <KiteLoader />
        <div className="text-[13px] font-semibold">Downloading Android (about 1.5 GB). Kite starts it by itself when it's ready.</div>
      </div>
    );
  }
  return (
    <div className="hero-note glass" title={reason}>
      <div className="hero-note-text text-[13px] font-medium">{plain(reason)}</div>
    </div>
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

function Group({ title, children }: { title: string; children: React.ReactNode }) {
  return (
    <div className="group">
      <div className="group-title">{title}</div>
      <div className="group-card">{children}</div>
    </div>
  );
}
