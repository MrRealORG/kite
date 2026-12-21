// Kite's bridge to the engine. In the app every call goes to `dsa` through Tauri; opened in a
// plain browser (design preview, `npm run dev`), it answers with sample data instead.
import type { UnlistenFn } from '@tauri-apps/api/event';

export const inApp = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

export type RunOutput = { code: number; stdout: string; stderr: string };

export type EngineState = 'Stopped' | 'Starting' | 'Active' | 'Dozing' | 'Frozen' | 'Stopping' | 'Stalled';

export type Status = {
  state: EngineState;
  last_reason?: string | null;
  problem?: string | null;
  virtualization_causes?: string[] | null;
  update_notice?: string | null;
};

/** How far the engine has got downloading Android, from its `update_notice`. */
export type ImageDownload = { version: string; percent: number; doneGb: number; totalGb: number };

export function imageDownload(status?: Status): ImageDownload | undefined {
  const m = status?.update_notice?.match(/downloading Android (\S+): (\d+)% \(([\d.]+) of ([\d.]+) GB\)/);
  if (!m) return undefined;
  return { version: m[1], percent: +m[2], doneGb: +m[3], totalGb: +m[4] };
}

export type Drive = { letter: string; free_gb: number; size_gb: number };

/** The PC's hard drives with their free space. */
export async function listDrives(): Promise<Drive[]> {
  if (!inApp)
    return [
      { letter: 'C:', free_gb: 3.4, size_gb: 119 },
      { letter: 'D:', free_gb: 212, size_gb: 465 }
    ];
  return invoke<Drive[]>('list_drives', {}).catch(() => []);
}

/** Where the engine keeps Android's system (its data folder), when it is installed. */
export async function engineDataFolder(): Promise<string | undefined> {
  if (!inApp) return 'C:\\ProgramData\\DSA';
  return (await invoke<string | null>('engine_data_folder', {}).catch(() => null)) ?? undefined;
}

export type App = {
  package: string;
  label: string;
  version_name?: string;
  icon_png?: string;
  app_bytes?: number;
  data_bytes?: number;
};

export type Settings = {
  clipboard: boolean;
  freeze: boolean;
  memory_limit_mb: number;
  arm_translation: boolean;
  developer_mode: boolean;
  adb_address?: string;
  links_in_android: boolean;
  stop_without_asking: boolean;
  file_sharing?: boolean;
  app_fullscreen?: string;
  render_gpu?: string;
  vulkan_driver?: 'auto' | 'native' | 'dozen';
};

export type ApkInfo = {
  package: string;
  label: string;
  version_name?: string;
  version_code?: number;
  icon?: { kind: string; png?: string; foreground?: { kind: string; png?: string } };
  size?: number;
  total_size?: number;
  android?: 'running' | 'stopped' | 'unreachable';
  installed?: { version_code: number; version_name: string } | null;
  install?: 'new' | 'update' | 'reinstall' | 'downgrade' | 'signature-mismatch' | null;
  runs_arm64?: boolean | null;
  abis?: string[];
};

export type Gapps = {
  installed: boolean;
  reinstall_needed: boolean;
  restart_needed: boolean;
  android?: { installed: boolean; active: boolean; device_id?: string } | null;
  registration_url: string;
};

export type Store = { id: string; name: string; package: string; installed: boolean; version: string };

export type InstallEvent =
  | { kind: 'stage'; stage: 'starting' | 'sending' | 'installing' | string }
  | { kind: 'progress'; percent: number }
  | { kind: 'done'; package: string }
  | { kind: 'error'; reason: string; message: string };

async function invoke<T>(cmd: string, args: Record<string, unknown>): Promise<T> {
  const { invoke } = await import('@tauri-apps/api/core');
  return invoke<T>(cmd, args);
}

/** Runs `dsa <args> --json` and parses what it printed. */
export async function dsaJson<T>(args: string[]): Promise<T> {
  if (!inApp) return mock<T>(args);
  const out = await invoke<RunOutput>('dsa', { args: [...args, '--json'] });
  if (out.code !== 0) throw new Error(firstLine(out.stderr) || `dsa ${args[0]} failed`);
  return JSON.parse(out.stdout) as T;
}

/** Runs `dsa <args>` for its effect. */
export async function dsaRun(args: string[]): Promise<void> {
  if (!inApp) {
    await sleep(350);
    if (args[0] === 'start' && new URLSearchParams(location.search).get('demo') === 'noimage')
      throw new Error(
        'dsa: Android did not start: the DSA service: Android is not started because it would have nothing to draw on: no GPU has a Vulkan driver DSA can use'
      );
    return;
  }
  const out = await invoke<RunOutput>('dsa', { args });
  if (out.code !== 0) throw new Error(firstLine(out.stderr) || `dsa ${args[0]} failed`);
}

export const engine = {
  status: () => dsaJson<Status>(['status', '--no-start']),
  start: () => dsaRun(['start']),
  stop: () => dsaRun(['stop']),
  apps: () => dsaJson<{ apps: App[] }>(['apps', 'list']).then(r => r.apps),
  launch: (pkg: string) => dsaRun(['launch', pkg, '--wait-first-frame']),
  uninstall: (pkg: string) => dsaRun(['apps', 'uninstall', pkg]),
  shortcut: (pkg: string) => dsaRun(['apps', 'desktop-shortcut', pkg]),
  appSettings: (pkg: string) => dsaRun(['apps', 'settings', pkg]),
  settings: () => dsaJson<Settings>(['settings']),
  set: (name: string, value: string) => dsaRun(['settings', 'set', name, value]),
  apkInfo: (file: string) => dsaJson<ApkInfo>(['apk-info', file]),
  memory: () => dsaJson<any>(['memory']),
  gapps: () => dsaJson<Gapps>(['gapps', 'status']),
  gappsInstall: () => dsaRun(['gapps', 'install']),
  gappsRemove: () => dsaRun(['gapps', 'remove']),
  stores: () => dsaJson<{ stores: Store[] }>(['stores', 'status']).then(r => r.stores),
  storeInstall: (id: string) => dsaRun(['stores', 'install', id]),
  restart: async () => {
    await dsaRun(['stop', '--wait']);
    await dsaRun(['start']);
  }
};

/** Installs `file`, calling `on` for each step until it is done or refused. */
export async function installApk(file: string, on: (e: InstallEvent) => void): Promise<void> {
  if (!inApp) return mockInstall(on);
  const { getCurrentWebviewWindow } = await import('@tauri-apps/api/webviewWindow');
  const win = getCurrentWebviewWindow();
  let unlisten: UnlistenFn | undefined;
  await new Promise<void>(async resolve => {
    unlisten = await win.listen<InstallEvent>('kite://install', ({ payload }) => {
      on(payload);
      if (payload.kind === 'done' || payload.kind === 'error') resolve();
    });
    invoke('install_apk', { path: file }).catch(e => {
      on({ kind: 'error', reason: 'other', message: String(e) });
      resolve();
    });
  });
  unlisten?.();
}

export type SetupEvent =
  | { kind: 'stage'; stage: 'finding' | 'downloading' | 'checking' | 'installing' | string }
  | { kind: 'progress'; percent: number; done_mb: number; total_mb: number }
  | { kind: 'done'; restart: boolean }
  | { kind: 'error'; message: string };

/** Whether the Android engine is installed on this PC. */
export async function engineInstalled(): Promise<boolean> {
  if (!inApp) return !new URLSearchParams(location.search).has('noengine');
  return invoke<boolean>('engine_installed', {});
}

/** Downloads and installs the Android engine (it then downloads Android itself). */
export async function setupEngine(on: (e: SetupEvent) => void, drive?: string): Promise<void> {
  if (!inApp) {
    on({ kind: 'stage', stage: 'downloading' });
    for (let p = 0; p <= 100; p += 10) {
      on({ kind: 'progress', percent: p, done_mb: p * 0.9, total_mb: 90 });
      await sleep(150);
    }
    on({ kind: 'stage', stage: 'installing' });
    await sleep(600);
    on({ kind: 'done', restart: false });
    return;
  }
  const { getCurrentWebviewWindow } = await import('@tauri-apps/api/webviewWindow');
  const win = getCurrentWebviewWindow();
  let unlisten: UnlistenFn | undefined;
  await new Promise<void>(async resolve => {
    unlisten = await win.listen<SetupEvent>('kite://setup', ({ payload }) => {
      on(payload);
      if (payload.kind === 'done' || payload.kind === 'error') resolve();
    });
    invoke('setup_engine', { drive: drive ?? null }).catch(e => {
      on({ kind: 'error', message: String(e) });
      resolve();
    });
  });
  unlisten?.();
}

/** The home screen app "Open Android" shows (Fossify Launcher, from F-Droid). */
export const LAUNCHER = 'org.fossify.home';

/**
 * Opens the whole Android screen: installs the small home screen app the first time,
 * then opens it in a window. `on` gets a line for each step.
 */
export async function openAndroid(installed: boolean, on: (line: string) => void): Promise<void> {
  if (!installed) {
    on('Getting the home screen (about 5 MB)…');
    const file = inApp ? await invoke<string>('fetch_launcher', {}) : 'launcher.apk';
    on('Installing the home screen…');
    let failed: string | undefined;
    await installApk(file, e => {
      if (e.kind === 'error') failed = e.message;
    });
    if (failed) throw new Error(failed);
  }
  on('Opening Android…');
  await engine.launch(LAUNCHER);
}

export async function openPanel() {
  if (inApp) await invoke('open_panel', {});
}

/** Opens the installer window for a file (from a drop on the panel). */
export async function openInstaller(path: string) {
  if (inApp) await invoke('open_installer', { path });
  else window.open(`?mode=install&file=${encodeURIComponent(path)}`, '_blank', 'width=440,height=560');
}

/** Windows' file picker for an APK; undefined if the user cancels. */
export async function pickApk(): Promise<string | undefined> {
  if (!inApp) return 'C:\\Users\\you\\Downloads\\Spotify.apk';
  return (await invoke<string | null>('pick_apk', {})) ?? undefined;
}

export async function windowControl(action: 'close' | 'minimize' | 'maximize') {
  if (!inApp) return;
  const { getCurrentWindow } = await import('@tauri-apps/api/window');
  const w = getCurrentWindow();
  if (action === 'close') await w.close();
  else if (action === 'minimize') await w.minimize();
  else await w.toggleMaximize();
}

export async function openUrl(url: string) {
  if (!inApp) return void window.open(url, '_blank');
  await invoke('open_url', { url });
}

/** What stops Android from starting, sorted so Kite can offer the fix. */
export type Blocker = 'no-image' | 'graphics' | 'other';

export function blocker(reason?: string | null): Blocker | undefined {
  if (!reason) return undefined;
  if (/no Android image is installed yet/i.test(reason)) return 'no-image';
  if (/Vulkan|Compatibility Pack|nothing to draw on/i.test(reason)) return 'graphics';
  return 'other';
}

/** The engine's message without its `dsa: the DSA service:` prefixes, in plain words when Kite knows it. */
export function plain(message: string): string {
  const m = message.replace(/^((dsa|the DSA service|Android did not start)\s*:\s*)+/i, '').trim();
  switch (blocker(m)) {
    case 'no-image':
      return 'Android is still downloading. Kite starts it when it is ready.';
    case 'graphics':
      return "AndroidLite could not initialize graphics. Check Settings → Graphics report.";
  }
  return m.charAt(0).toUpperCase() + m.slice(1);
}

export const GRAPHICS_PACK_PAGE = 'https://apps.microsoft.com/detail/9NQPSL29BFFF';

/** Installs the graphics pack with winget; opens its Store page when that can't. */
export async function installGraphicsPack(): Promise<'installed' | 'store'> {
  if (!inApp) {
    await sleep(800);
    return 'installed';
  }
  try {
    await invoke('install_graphics_pack', {});
    return 'installed';
  } catch {
    await openUrl(GRAPHICS_PACK_PAGE);
    return 'store';
  }
}

export function iconSrc(png?: string) {
  return png ? `data:image/png;base64,${png}` : undefined;
}

export function apkIcon(info?: ApkInfo) {
  if (!info?.icon) return undefined;
  if (info.icon.kind === 'image') return iconSrc(info.icon.png);
  if (info.icon.foreground?.kind === 'image') return iconSrc(info.icon.foreground.png);
  return undefined;
}

export function fileName(path: string) {
  return path.split(/[\\/]/).pop() ?? path;
}

export function bytes(n?: number) {
  if (!n) return '';
  const mb = n / 1024 / 1024;
  return mb >= 1024 ? `${(mb / 1024).toFixed(1)} GB` : `${mb.toFixed(mb < 10 ? 1 : 0)} MB`;
}

/** Plain words for the engine's refusal codes. */
export function reasonText(reason: string) {
  const words: Record<string, string> = {
    incompatible: "This app isn't made for this Android.",
    'conflicting-signature': 'A different copy of this app is already installed.',
    'signature-mismatch': 'A different copy of this app is already installed.',
    'invalid-apk': "This file isn't a working Android app.",
    'insufficient-storage': "Android is out of space.",
    downgrade: 'A newer version is already installed.',
    blocked: 'Android blocked this app.',
    'translation-off': 'This app needs ARM support. Turn on "Run ARM apps" in Kite.',
    'app-bundle': "This is a developer bundle (.aab), not an installable app.",
    'encrypted-bundle': "This bundle is encrypted and can't be installed.",
    'engine-missing': "The Android engine isn't installed yet.",
    'virtualization-off': 'Turn on virtualization in your PC BIOS first.'
  };
  return words[reason] ?? 'Something went wrong while installing.';
}

const sleep = (ms: number) => new Promise(r => setTimeout(r, ms));
const firstLine = (s: string) => plain(s.trim().split('\n')[0]);

// ---- sample data for the design preview ---------------------------------------------------

const sample = (name: string, label: string, v = '1.0') => ({ package: name, label, version_name: v });

async function mock<T>(args: string[]): Promise<T> {
  await sleep(250);
  const params = new URLSearchParams(location.search);
  switch (args[0]) {
    case 'status': {
      if (params.has('noengine')) throw new Error('The Android engine is not installed');
      const demo = params.get('demo');
      if (demo === 'gpu')
        return {
          state: 'Stopped',
          last_reason:
            'the DSA service: Android is not started because it would have nothing to draw on: no GPU has a Vulkan driver DSA can use'
        } as T;
      if (demo === 'noimage') {
        const w = window as unknown as { __dl?: number };
        w.__dl = Math.min(1.1, (w.__dl ?? 0.38) + 0.012);
        return {
          state: 'Stopped',
          last_reason: 'no Android image is installed yet; the service downloads one after installation',
          update_notice: `downloading Android 16.0.0: ${Math.round((w.__dl / 1.1) * 100)}% (${w.__dl.toFixed(2)} of 1.1 GB)`
        } as T;
      }
      return { state: 'Active' } as T;
    }
    case 'apps':
      return {
        apps: [
          sample('org.telegram.messenger', 'Telegram', '11.5'),
          sample('com.spotify.music', 'Spotify', '9.0'),
          sample('org.mozilla.firefox', 'Firefox', '134'),
          sample('com.whatsapp', 'WhatsApp', '2.24'),
          sample('com.google.android.calculator', 'Calculator', '8.6'),
          sample('org.videolan.vlc', 'VLC', '3.6')
        ]
      } as T;
    case 'settings':
      return {
        clipboard: true,
        freeze: true,
        memory_limit_mb: 0,
        arm_translation: true,
        developer_mode: false,
        adb_address: '127.0.0.1:58526',
        links_in_android: false,
        stop_without_asking: false,
        file_sharing: true,
        app_fullscreen: 'window'
      } as T;
    case 'apk-info': {
      const already = params.get('demo') === 'installed';
      return {
        package: 'org.telegram.messenger',
        label: 'Telegram',
        version_name: '11.5.3',
        size: 78_000_000,
        android: 'running',
        installed: already ? { version_code: 5000, version_name: '11.5.3' } : null,
        install: already ? 'reinstall' : 'new'
      } as T;
    }
    case 'gapps':
      return {
        installed: params.get('demo') === 'play',
        reinstall_needed: false,
        restart_needed: false,
        android: { installed: true, active: true, device_id: '3a1f9c0d2b7e4410' },
        registration_url: 'https://www.google.com/android/uncertified/'
      } as T;
    case 'stores':
      return {
        stores: [
          { id: 'aurora', name: 'Aurora Store', package: 'com.aurora.store', installed: false, version: '' },
          { id: 'fdroid', name: 'F-Droid', package: 'org.fdroid.fdroid', installed: true, version: '1.21' },
          { id: 'onestore', name: 'ONE store', package: 'com.skt.skaf.A000Z00040', installed: false, version: '' }
        ]
      } as T;
    case 'memory':
      return { guest: { mem_total_kb: 1_048_576, mem_free_kb: 402_000 } } as T;
  }
  return {} as T;
}

async function mockInstall(on: (e: InstallEvent) => void) {
  const fail = new URLSearchParams(location.search).get('demo') === 'error';
  on({ kind: 'stage', stage: 'starting' });
  await sleep(900);
  on({ kind: 'stage', stage: 'sending' });
  for (let p = 0; p <= 100; p += 4) {
    on({ kind: 'progress', percent: p });
    await sleep(60);
    if (fail && p >= 64) {
      on({ kind: 'error', reason: 'insufficient-storage', message: 'not enough space on /data' });
      return;
    }
  }
  on({ kind: 'stage', stage: 'installing' });
  await sleep(1200);
  on({ kind: 'done', package: 'org.telegram.messenger' });
}
