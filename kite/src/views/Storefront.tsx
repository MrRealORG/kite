import { useEffect, useRef, useState } from "react";
import {
  ArrowRight,
  Bookmark,
  Check,
  ChevronLeft,
  ChevronRight,
  Compass,
  Download,
  Gamepad2,
  LayoutGrid,
  Library,
  LoaderCircle,
  Minus,
  PackageOpen,
  Plus,
  Search,
  Settings2,
  Square,
  X,
  Trash2,
  Keyboard,
  CloudOff,
  HardDrive,
  Info,
  ScanLine,
  Calculator,
  Monitor,
  Sun,
  Moon,
  ChevronDown,
} from "lucide-react";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { listen } from "@tauri-apps/api/event";
import KiteScene from "../components/KiteScene";
import { setPref, usePrefs, type Motion } from "../lib/prefs";
import catalog from "../catalog.json";
import "./store.css";

const pages = {
  Discover: Compass,
  Apps: LayoutGrid,
  Games: Gamepad2,
  Library: Library,
  Saved: Bookmark,
  Settings: Settings2,
};
type Page = keyof typeof pages;
type Item = (typeof catalog)[number];
const apps = catalog.filter((a) => !a.game);
const games = catalog.filter((a) => a.game);
const native = "__TAURI_INTERNALS__" in window;
const win = native ? getCurrentWindow() : null;
const size = (n: number) =>
  n >= 1e6 ? (n / 1e6).toFixed(1) + " MB" : Math.ceil(n / 1000) + " KB";
const themes = { Light: Sun, Dark: Moon, System: Monitor };
const initialTheme = localStorage.getItem("kite.theme") || "Light";
const readSaved = (): string[] => {
  try {
    const ids = JSON.parse(localStorage.getItem("kite.saved") || "[]");
    return Array.isArray(ids) ? ids.filter((i) => typeof i === "string") : [];
  } catch {
    return [];
  }
};
function Icon({ app }: { app: Item }) {
  if (app.id === "dudeofx.eval")
    return (
      <span className="icon calc">
        <Calculator />
      </span>
    );
  if (app.id === "tk.al54.dev.badpixels")
    return (
      <span className="icon pixel">
        <ScanLine />
      </span>
    );
  return <img alt="" className="icon" src={"/icons/" + app.id + ".png"} />;
}

export default function Storefront() {
  const [page, setPage] = useState<Page>("Discover"),
    [query, setQuery] = useState(""),
    [saved, setSaved] = useState(readSaved);
  const [selected, select] = useState<Item>(),
    [library, setLibrary] = useState<string[]>([]),
    [busy, setBusy] = useState(""),
    [error, setError] = useState(""),
    [toast, message] = useState("");
  const [theme, setTheme] = useState(initialTheme),
    [slide, setSlide] = useState(0),
    [drag, setDrag] = useState(false),
    [sort, sortBy] = useState("Featured");
  const [confirm, ask] = useState(false);
  const { motion } = usePrefs();
  const search = useRef<HTMLInputElement>(null),
    content = useRef<HTMLElement>(null),
    dialog = useRef<HTMLDialogElement>(null);
  const serial = useRef(Promise.resolve());
  const q = query.trim().toLowerCase();
  const has = (a: Item) => library.includes(a.id);
  const bookmark = (a: Item) => {
    const next = saved.includes(a.id)
      ? saved.filter((id) => id !== a.id)
      : [...saved, a.id];
    setSaved(next);
    localStorage.setItem("kite.saved", JSON.stringify(next));
  };
  function go(p: Page) {
    setPage(p);
    setQuery("");
    select(undefined);
    sortBy("Featured");
    content.current?.scrollTo(0, 0);
  }
  const refresh = async () => {
    if (native) setLibrary(await invoke<string[]>("library"));
  };
  const report = (e: unknown) => setError(String(e));
  function run(id?: string, file?: string) {
    if (!native) {
      setError("Open the Windows version of KITE to download and launch APKs.");
      return;
    }
    serial.current = serial.current.then(async () => {
      setBusy(id || "file");
      message("");
      try {
        if (!id && !file)
          file = (await invoke<string | null>("pick_apk")) || undefined;
        if (!id && !file) return;
        const opened = await invoke<string>(
          id ? "play" : "import_apk",
          id ? { id } : { path: file },
        );
        message(
          "Opening " + (catalog.find((a) => a.id === opened)?.name || "app"),
        );
        select(undefined);
      } catch (e) {
        report(e);
      } finally {
        setBusy("");
        await refresh().catch(report);
      }
    });
  }
  async function remove(a: Item) {
    try {
      await invoke("remove_app", { id: a.id });
      await refresh();
      select(undefined);
      message(a.name + " removed from Library");
    } catch (e) {
      report(e);
    }
  }
  useEffect(() => {
    if (!native) return;
    const incoming = () =>
      invoke<string[]>("pending")
        .then((paths) => paths.forEach((p) => run(undefined, p)))
        .catch(report);
    const files = listen("open-files", incoming);
    files.then(incoming).catch(report);
    const drop = getCurrentWebview().onDragDropEvent(({ payload: p }) => {
      setDrag(p.type === "enter" || p.type === "over");
      if (p.type === "drop") p.paths.forEach((path) => run(undefined, path));
    });
    refresh().catch(report);
    return () => {
      files.then((f) => f());
      drop.then((f) => f());
    };
  }, []);
  useEffect(() => {
    function hotkey(e: KeyboardEvent) {
      if (dialog.current?.open) return;
      if (e.ctrlKey && e.key.toLowerCase() === "k") {
        e.preventDefault();
        search.current?.focus();
        search.current?.select();
      }
      if (e.ctrlKey && e.key.toLowerCase() === "o") {
        e.preventDefault();
        if (!busy) run();
      }
      if (e.key === "Escape") {
        setQuery("");
        search.current?.blur();
      }
    }
    window.addEventListener("keydown", hotkey);
    return () => window.removeEventListener("keydown", hotkey);
  }, [busy]);
  useEffect(() => {
    if (toast) {
      const h = setTimeout(() => message(""), 3200);
      return () => clearTimeout(h);
    }
  }, [toast]);
  useEffect(() => {
    ask(false);
    if (selected || error) dialog.current?.showModal();
    else dialog.current?.close();
  }, [selected, error]);
  function close() {
    setError("");
    select(undefined);
  }
  function nav(p: Page) {
    const I = pages[p],
      active = page === p && !q;
    return (
      <button
        key={p}
        className={active ? "active" : ""}
        aria-current={active ? "page" : undefined}
        onClick={() => go(p)}
      >
        <I />
        {p}
        {p === "Library" && library.length > 0 && (
          <small>{library.length}</small>
        )}
      </button>
    );
  }
  function action(a: Item, full = false) {
    const doing = busy === a.id,
      installed = has(a);
    return (
      <button
        className={"action " + (full ? "full" : "")}
        disabled={!!busy}
        onClick={() => run(a.id)}
        title={installed ? "Open offline" : "Download from F-Droid and open"}
      >
        {doing ? (
          <LoaderCircle className="spin" />
        ) : full && !installed ? (
          <Download />
        ) : null}
        {doing
          ? installed
            ? "Starting"
            : "Getting"
          : installed
            ? "Open"
            : full
              ? "Get & open"
              : "Get"}
      </button>
    );
  }
  function item(a: Item) {
    return (
      <article key={a.id}>
        <button className="entry" onClick={() => select(a)}>
          <Icon app={a} />
          <span className="title">
            <strong>{a.name}</strong>
            <small>
              {a.genre} <i>·</i> {has(a) ? "Offline" : size(a.size)}
            </small>
          </span>
        </button>
        {action(a)}
      </article>
    );
  }
  function section(title: "Apps" | "Games", items: Item[]) {
    return (
      <section>
        <div className="sectionTitle">
          <h2>{title}</h2>
          <button className="link" onClick={() => go(title)}>
            See all <ChevronRight />
          </button>
        </div>
        <div className={"grid " + title}>{items.map(item)}</div>
      </section>
    );
  }
  const list = q
    ? catalog.filter((a) =>
        [a.name, a.genre, a.id, a.game ? "games" : "apps"]
          .join(" ")
          .toLowerCase()
          .includes(q),
      )
    : page === "Apps"
      ? apps
      : page === "Games"
        ? games
        : catalog.filter((a) =>
            page === "Saved" ? saved.includes(a.id) : has(a),
          );
  const sorted = [...list];
  if (sort === "Name") sorted.sort((a, b) => a.name.localeCompare(b.name));
  if (sort === "Size") sorted.sort((a, b) => a.size - b.size);
  const home = !q && page === "Discover";
  return (
    <div className="shell" data-theme={theme}>
      <aside>
        <div className="brand" data-tauri-drag-region>
          <img alt="" src="/app-icon.svg" />
          KITE
        </div>
        <nav>
          {nav("Discover")}
          {nav("Apps")}
          {nav("Games")}
          <hr />
          {nav("Library")}
          {nav("Saved")}
        </nav>
        <nav className="bottom">
          {nav("Settings")}
          <div className="status">
            <b />
            KITE Core<span>0.3</span>
          </div>
        </nav>
      </aside>
      <div className="workspace">
        <header data-tauri-drag-region>
          <label className="search">
            <Search />
            <input
              ref={search}
              value={query}
              onChange={(e) => {
                setQuery(e.target.value);
                content.current?.scrollTo(0, 0);
              }}
              placeholder="Search apps and games"
              aria-label="Search apps and games"
            />
            {query ? (
              <button aria-label="Clear search" onClick={() => setQuery("")}>
                <X />
              </button>
            ) : (
              <kbd>Ctrl K</kbd>
            )}
          </label>
          <button
            className="import"
            disabled={!!busy}
            onClick={() => run()}
            title="Ctrl O"
          >
            {busy === "file" ? <LoaderCircle className="spin" /> : <Plus />}Open
            APK
          </button>
          <div className="window">
            <button aria-label="Minimize" onClick={() => win?.minimize()}>
              <Minus />
            </button>
            <button aria-label="Maximize" onClick={() => win?.toggleMaximize()}>
              <Square />
            </button>
            <button aria-label="Close" onClick={() => win?.close()}>
              <X />
            </button>
          </div>
        </header>
        <main ref={content}>
          {home ? (
            <>
              <div className={"hero " + (slide ? "snow" : "coast")}>
                {!slide && (
                  <KiteScene
                    className="kite"
                    mode={busy ? "climb" : "float"}
                    altitude={busy ? 0.66 : 0.5}
                  />
                )}
                <div className="copy">
                  <div className="overline">
                    {slide ? "GAME COLLECTION" : "KITE CORE"}
                  </div>
                  <h1>{slide ? "Take a break." : "Ready to fly."}</h1>
                  <p>
                    {slide
                      ? "Four quick games with desktop controls."
                      : "Lightweight apps and games for Windows."}
                  </p>
                  <button onClick={() => go(slide ? "Games" : "Apps")}>
                    {slide ? "Browse games" : "Explore apps"}
                    <ArrowRight />
                  </button>
                </div>
                <div className="slides">
                  {[ChevronLeft, ChevronRight].map((I, i) => (
                    <button
                      key={i}
                      aria-label={i ? "Next feature" : "Previous feature"}
                      onClick={() => setSlide(1 - slide)}
                    >
                      <I />
                    </button>
                  ))}
                </div>
              </div>
              {section("Apps", apps)}
              {section("Games", games)}
            </>
          ) : !q && page === "Settings" ? (
            <>
              <h1>Settings</h1>
              <h2>Appearance</h2>
              <div className="row">
                <div>
                  Theme<small>Choose a look for the launcher.</small>
                </div>
                <div className="toggle">
                  {Object.entries(themes).map(([name, I]) => (
                    <button
                      key={name}
                      aria-pressed={theme === name}
                      onClick={() => {
                        localStorage.setItem("kite.theme", name);
                        setTheme(name);
                      }}
                    >
                      <I />
                      {name}
                    </button>
                  ))}
                </div>
              </div>
              <div className="row">
                <div>
                  Motion<small>Reduce animation on slower PCs.</small>
                </div>
                <div className="toggle">
                  {(["full", "reduced", "off"] as Motion[]).map((m) => (
                    <button
                      key={m}
                      aria-pressed={m === motion}
                      onClick={() => setPref("motion", m)}
                    >
                      {m}
                    </button>
                  ))}
                </div>
              </div>
              <h2>On this PC</h2>
              <div className="row">
                <div>
                  Offline packages
                  <small>
                    {library.length} in your library ·{" "}
                    {size(catalog.filter(has).reduce((t, a) => t + a.size, 0))}
                  </small>
                </div>
                <button className="link" onClick={() => go("Library")}>
                  Manage <ChevronRight />
                </button>
              </div>
              <div className="row">
                <div>
                  KITE Core 0.3.0
                  <small>
                    Only the seven listed APK versions are supported. Downloads
                    come from F-Droid and are checked against the built-in
                    SHA-256 list.
                  </small>
                </div>
                <Info />
              </div>
              <div className="row">
                <div>
                  Shortcuts
                  <small>
                    Ctrl K to search · Ctrl O to open an APK · Esc to close
                    dialogs
                  </small>
                </div>
                <Keyboard />
              </div>
            </>
          ) : (
            <>
              <div className="heading">
                <h1>{q ? "Search results" : page}</h1>
                {list.length > 1 && (
                  <label className="sort">
                    <select
                      aria-label="Sort"
                      value={sort}
                      onChange={(e) => sortBy(e.target.value)}
                    >
                      <option>Featured</option>
                      <option>Name</option>
                      <option>Size</option>
                    </select>
                    <ChevronDown />
                  </label>
                )}
              </div>
              {list.length ? (
                <>
                  <p className="sub">
                    {q
                      ? list.length + " matched"
                      : page === "Library"
                        ? "Ready to open offline. Select an app to manage its download."
                        : page === "Saved"
                          ? "Bookmarked on this PC."
                          : "Select a title for details and controls. Choose Get to download and open."}
                  </p>
                  <div className="grid listing">{sorted.map(item)}</div>
                </>
              ) : (
                <div className="empty">
                  {q ? (
                    <Search />
                  ) : page === "Saved" ? (
                    <Bookmark />
                  ) : (
                    <PackageOpen />
                  )}
                  <h2>
                    {q
                      ? "No matches"
                      : page === "Saved"
                        ? "No saved titles yet"
                        : "Your library is empty"}
                  </h2>
                  <p>
                    {q
                      ? "Try a name or category."
                      : page === "Saved"
                        ? "Choose Save in the app details to keep a favorite here."
                        : "Get an app from Discover or drop a supported APK here."}
                  </p>
                  <button
                    className="action full"
                    onClick={() => go("Discover")}
                  >
                    Browse Discover
                  </button>
                </div>
              )}
            </>
          )}
        </main>
      </div>
      <dialog
        ref={dialog}
        onCancel={close}
        onClick={(e) => {
          if (e.target === dialog.current) close();
        }}
      >
        <div className="detail">
          <button className="close" aria-label="Close details" onClick={close}>
            <X />
          </button>
          {error ? (
            <>
              <CloudOff />
              <h2>Couldn’t open app</h2>
              <p>{error}</p>
              <button className="action full" onClick={close}>
                Got it
              </button>
            </>
          ) : (
            selected && (
              <>
                <Icon app={selected} />
                <h2>{selected.name}</h2>
                <p>
                  {selected.genre} · v{selected.version} · {size(selected.size)}
                </p>
                <div className="actions">
                  {action(selected, true)}
                  <button
                    className="save"
                    aria-pressed={saved.includes(selected.id)}
                    onClick={() => bookmark(selected)}
                  >
                    <Bookmark />
                    {saved.includes(selected.id) ? "Saved" : "Save"}
                  </button>
                </div>
                <div className="hint">
                  <Keyboard />
                  <span>{selected.controls}</span>
                </div>
                <div className="hint">
                  <HardDrive />
                  <span>
                    {has(selected) ? "Available offline" : "F-Droid download"} ·{" "}
                    {selected.core === "dex"
                      ? "Selected DEX methods with KITE controls"
                      : "Offline web content from the APK"}
                  </span>
                </div>
                <details>
                  <summary>Package information</summary>
                  <small>
                    {selected.file}
                    <br />
                    SHA-256
                    <br />
                    {selected.sha256}
                  </small>
                </details>
                {has(selected) && (
                  <button
                    className="remove"
                    disabled={!!busy}
                    onClick={() => (confirm ? remove(selected) : ask(true))}
                  >
                    <Trash2 />
                    {confirm
                      ? "Confirm removal of local APK"
                      : "Remove download"}
                  </button>
                )}
              </>
            )
          )}
        </div>
      </dialog>
      {drag && (
        <div className="drop">
          <PackageOpen />
          Drop an APK to open
        </div>
      )}
      {!!toast && (
        <div className="toast" role="status">
          <Check />
          {toast}
        </div>
      )}
    </div>
  );
}
