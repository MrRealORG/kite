import { createRoot } from 'react-dom/client';
import '@fontsource-variable/inter';
import { applyToDocument } from './lib/prefs';
import Storefront from './views/Storefront';
applyToDocument();
createRoot(document.getElementById('root')!).render(<Storefront />);
