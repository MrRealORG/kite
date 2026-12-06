import { StrictMode, lazy, Suspense } from 'react';
import { createRoot } from 'react-dom/client';
import { MotionConfig } from 'motion/react';
import './styles.css';
import { applyToDocument, usePrefs } from './lib/prefs';

// Each window loads only its own view: the installer never pulls in the panel's code.
const Panel = lazy(() => import('./views/Panel'));
const Installer = lazy(() => import('./views/Installer'));

const params = new URLSearchParams(location.search);
const mode = params.get('mode') ?? 'panel';
const file = params.get('file') ?? 'C:\\Users\\you\\Downloads\\Telegram.apk';

applyToDocument();

function Root() {
  const { motion } = usePrefs();
  return (
    <MotionConfig reducedMotion={motion === 'off' ? 'always' : 'never'}>
      <Suspense fallback={null}>{mode === 'install' ? <Installer file={file} /> : <Panel />}</Suspense>
    </MotionConfig>
  );
}

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <Root />
  </StrictMode>
);
