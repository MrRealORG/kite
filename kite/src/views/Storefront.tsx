import { useEffect, useRef, useState } from 'react';
import {
  FlaskConical,
  Zap,
  ArrowRight,
  ArrowUpRight,
  Bookmark,
  ChevronRight,
  Compass,
  Gamepad2,
  LayoutGrid,
  Library,
  LoaderCircle,
  Minus,
  PackagePlus,
  Search,
  Settings,
  ShoppingBag,
  Square,
  X,
} from 'lucide-react';
import { engine, inApp, openUrl, windowControl, type App, type Status } from '../lib/dsa';
import catalog from '../catalog.json';
import '@fontsource-variable/inter';
import './store.css';

const pages = { Discover: Compass, Instant: Zap, Apps: LayoutGrid, Games: Gamepad2, Saved: Bookmark };
type Page = keyof typeof pages;
type Entry = (typeof catalog)[number];
type Props = {
  apps: App[];
  status?: Status;
  hasEngine?: boolean;
  onLibrary: () => void;
  onSources: () => void;
  onSettings: () => void;
  onImport: () => Promise<void>;
  say: (message: string, error?: boolean) => void;
};

function savedIds(): string[] {
  try {
    const ids = JSON.parse(localStorage.getItem('kite.saved') || '[]');
    return catalog.filter((i) => Array.isArray(ids) && ids.includes(i.id)).map((i) => i.id);
  } catch {
    return [];
  }
}

export default function Storefront({
  apps,
  status,
  hasEngine,
  onLibrary,
  onSources,
  onSettings,
  onImport,
  say,
}: Props) {
  const [page, setPage] = useState<Page>('Discover');
  const [query, setQuery] = useState('');
  const [saved, setSaved] = useState(savedIds);
  const [selected, select] = useState<Entry>();
  const [busy, setBusy] = useState('');
  const search = useRef<HTMLInputElement>(null);
  const lab = useRef<HTMLDialogElement>(null);
  const [test, setTest] = useState<Entry>();
  const modal = useRef<HTMLDialogElement>(null);
  const pane = useRef<HTMLDivElement>(null);
  const running = ['Active', 'Dozing', 'Frozen'].includes(status?.state || '');
  const installed = (item: Entry) => apps.some((a) => a.package === item.id);
  const go = (next: Page) => {
    setPage(next);
    setQuery('');
  };
  useEffect(() => {
    pane.current?.scrollTo(0, 0);
  }, [page, query]);
  useEffect(() => {
    if (selected) modal.current?.showModal();
  }, [selected]);
  useEffect(() => {
    function key(e: KeyboardEvent) {
      if (modal.current?.open || lab.current?.open) return;
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k') {
        e.preventDefault();
        search.current?.select();
      } else if (e.key === 'Escape') setQuery('');
    }
    window.addEventListener('keydown', key);
    return () => window.removeEventListener('keydown', key);
  }, []);

  function bookmark(id: string) {
    const ids = saved.includes(id) ? saved.filter((k) => k !== id) : [...saved, id];
    setSaved(ids);
    try {
      localStorage.setItem('kite.saved', JSON.stringify(ids));
    } catch {
      say('Could not save to this device.', true);
    }
  }

  async function install(item: Entry) {
    if (busy) return;
    modal.current?.close();
    if (!inApp) return say('Preview only. Use the Windows app to install or launch.');
    if (!item.core && !hasEngine) {
      onLibrary();
      say('Set up Android in Library first.');
      return;
    }
    setBusy(item.id);
    try {
      if (!item.core && installed(item)) await engine.launch(item.id);
      else {
        const { invoke } = await import('@tauri-apps/api/core');
        await invoke('store_install', { id: item.id });
      }
    } catch (e) {
      say(String(e), true);
    } finally {
      setBusy('');
    }
  }

  function experiments(item?: Entry) {
    modal.current?.close();
    setTest(item);
    lab.current?.showModal();
  }

  async function runTest() {
    if (busy) return;
    lab.current?.close();
    if (!inApp) return say('Open the Windows build to test APKs.');
    setBusy(test?.id || 'local');
    try {
      const { invoke } = await import('@tauri-apps/api/core');
      const started = await invoke<boolean>('test_lunaria', { id: test?.id ?? null });
      if (started) say('Lunaria started. Check its window for the result.');
    } catch (e) {
      say(String(e), true);
    } finally {
      setBusy('');
    }
  }
  const action = (item: Entry) => (
    <button
      className="kt-get"
      data-core={item.core ? 'yes' : undefined}
      disabled={!!busy || (!item.core && hasEngine === undefined)}
      onClick={() => install(item)}
    >
      {busy === item.id ? (
        <LoaderCircle aria-label="Working" className="animate-spin" />
      ) : item.core ? (
        'Play'
      ) : installed(item) ? (
        'Open'
      ) : (
        'Get'
      )}
    </button>
  );
  const icon = (item: Entry) => <img alt="" src={'/icons/' + item.id + '.png'} />;
  const section = (items: Entry[], title: string, target?: Page) => (
    <section className={target === 'Instant' || (!query && page === 'Instant') ? 'kt-quick' : undefined}>
      <div className="kt-heading">
        <h2>{title}</h2>
        {target && (
          <button onClick={() => go(target)}>
            See all <ChevronRight />
          </button>
        )}
      </div>
      <div className="kt-grid">
        {items.map((item) => (
          <article key={item.id}>
            <button className="kt-info" onClick={() => select(item)}>
              {icon(item)}
              <span>
                <strong title={item.name}>{item.name}</strong>
                <small>
                  {item.genre}
                  {item.core && ' · Core'}
                </small>
              </span>
            </button>
            {action(item)}
          </article>
        ))}
      </div>
      {!items.length && (
        <p className="kt-empty">
          {query ? 'No matches in the KITE catalog.' : 'Open an app’s details and select Save to keep it here.'}
        </p>
      )}
    </section>
  );
  const term = query.trim().toLowerCase();
  const matches = catalog.filter((i) =>
    term
      ? [i.name, i.genre, i.id].some((t) => t.toLowerCase().includes(term))
      : page === 'Instant'
        ? !!i.core
        : page === 'Saved'
          ? saved.includes(i.id)
          : i.game === (page === 'Games'),
  );
  const nav = (p: Page) => {
    const Icon = pages[p];
    return (
      <button aria-current={!term && page === p ? 'page' : undefined} onClick={() => go(p)}>
        <Icon />
        {p}
      </button>
    );
  };
  return (
    <div className="kt">
      <aside>
        <div className="kt-brand" data-tauri-drag-region>
          <img src="/app-icon.svg" alt="" />
          KITE
        </div>
        <nav>
          {nav('Discover')}
          {nav('Instant')}
          {nav('Apps')}
          {nav('Games')}
          <hr />
          <button onClick={onLibrary}>
            <Library />
            Library
          </button>
          {nav('Saved')}
          <button onClick={onSources}>
            <ShoppingBag />
            Sources
          </button>
        </nav>
        <nav className="kt-bottom">
          <button onClick={() => experiments()}>
            <FlaskConical />
            Test lab
          </button>
          <button onClick={onSettings}>
            <Settings />
            Settings
          </button>
          <button onClick={onLibrary} className="kt-state">
            <i data-live={running} />
            {hasEngine === false ? 'Set up Android' : running ? 'Android online' : status?.state || 'Checking…'}
          </button>
        </nav>
      </aside>
      <main>
        <header data-tauri-drag-region>
          <label>
            <Search />
            <input
              type="search"
              placeholder="Search apps and games"
              aria-label="Search apps and games"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              ref={search}
            />
            {!query && <kbd>Ctrl K</kbd>}
          </label>
          <button className="kt-import" onClick={() => onImport().catch((e) => say(String(e), true))}>
            <PackagePlus />
            Import APK
          </button>
          <div className="kt-controls">
            <button aria-label="Minimize" onClick={() => windowControl('minimize')}>
              <Minus />
            </button>
            <button aria-label="Maximize" onClick={() => windowControl('maximize')}>
              <Square />
            </button>
            <button aria-label="Close" onClick={() => windowControl('close')}>
              <X />
            </button>
          </div>
        </header>
        <div className="kt-scroll" ref={pane}>
          {busy && (
            <p role="status" className="kt-note">
              Preparing {catalog.find((i) => i.id === busy)?.name || 'local APK'}…
            </p>
          )}
          {hasEngine === false && !term && page === 'Apps' && (
            <button onClick={onLibrary} className="kt-note">
              Set up AndroidLite for standard installs <ArrowRight />
            </button>
          )}
          {page === 'Discover' && !term ? (
            <>
              <div className="kt-hero">
                <div className="kt-kicker">KITE CORE</div>
                <h1>Instant play.</h1>
                <p>Four games. No Android setup.</p>
                <button onClick={() => go('Instant')}>
                  Play with Core <ArrowRight />
                </button>
              </div>
              {section(
                catalog.filter((i) => i.core),
                'Instant games',
                'Instant',
              )}
              {section(catalog.filter((i) => !i.game).slice(0, 6), 'Essential apps', 'Apps')}
              {section(catalog.filter((i) => i.game && !i.core).slice(0, 6), 'Games to try', 'Games')}
            </>
          ) : (
            <>
              {section(matches, term ? 'Search results' : page)}
              {page === 'Instant' && !term && (
                <p className="kt-empty">
                  KITE Core opens the web game inside each supported APK in its own window. The first launch
                  downloads the game from F-Droid. Open a title for controls.
                </p>
              )}
            </>
          )}
        </div>
      </main>
      <dialog ref={modal} onClose={() => select(undefined)} aria-labelledby="kt-title">
        {selected && (
          <>
            <button className="kt-close" aria-label="Close details" onClick={() => modal.current?.close()}>
              <X />
            </button>
            {icon(selected)}
            <h2 id="kt-title">{selected.name}</h2>
            <p>
              {selected.genre} · {selected.version} · {(selected.size / 1e6).toFixed(1)} MB
            </p>
            <button
              className="kt-source"
              onClick={() => openUrl('https://f-droid.org/packages/' + selected.id + '/')}
            >
              F-Droid <ArrowUpRight />
            </button>
            {selected.core ? (
              <>
                <p>
                  <strong>KITE Core</strong> · Experimental
                </p>
                <p>{selected.controls}</p>
                <p>Plays the bundled web game without AndroidLite. Android-only features may be unavailable.</p>
              </>
            ) : (
              <p>Requires AndroidLite. Compatibility untested.</p>
            )}
            <div className="kt-actions">
              {action(selected)}
              <button aria-pressed={saved.includes(selected.id)} onClick={() => bookmark(selected.id)}>
                <Bookmark />
                {saved.includes(selected.id) ? 'Saved' : 'Save'}
              </button>
            </div>
            <button className="kt-source" onClick={() => experiments(selected)}>
              Test with Lunaria <FlaskConical />
            </button>
          </>
        )}
      </dialog>
      <dialog ref={lab} aria-labelledby="lab-title">
        <button className="kt-close" aria-label="Close lab" onClick={() => lab.current?.close()}>
          <X />
        </button>
        <h2 id="lab-title">Test lab</h2>
        <p>
          Try {test?.name || 'a local APK'} in Lunaria without starting AndroidLite. This experimental runtime
          may crash or display a black screen.
        </p>
        <button className="kt-source" onClick={() => openUrl('https://github.com/yui0/lunaria/releases')}>
          Lunaria releases <ArrowUpRight />
        </button>
        <p>
          Only use trusted files. Select the extracted lunaria.exe
          {test ? ' to download and run this app.' : ' and then your APK.'} Apps run outside AndroidLite’s VM.
        </p>
        <div className="kt-actions">
          <button disabled={!!busy} className="kt-get" onClick={runTest}>
            Choose lunaria.exe
          </button>
        </div>
        <button
          className="kt-source"
          onClick={() =>
            openUrl(
              'https://github.com/MrRealORG/kite/issues/new?title=' +
                encodeURIComponent('[Compatibility] ' + (test?.name || 'Local APK')) +
                '&body=' +
                encodeURIComponent(
                  'Package and version — ' +
                    (test ? test.id + ' ' + test.version : '') +
                    '\nWindows build — \nKITE build and engine version — \nCPU, GPU and renderer — \nSteps and last working screen — \nControls, audio and performance — \nRemove personal information before posting.',
                ),
            )
          }
        >
          Report a test on GitHub <ArrowUpRight />
        </button>
      </dialog>
    </div>
  );
}
