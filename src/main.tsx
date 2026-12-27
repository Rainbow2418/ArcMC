import React from 'react';
import ReactDOM from 'react-dom/client';
import App from './App';
import './styles/theme.css';

// Disable browser-like default context menu outside text inputs so the app behaves like a native desktop client
window.addEventListener('contextmenu', (e) => {
  const target = e.target as HTMLElement | null;
  if (target) {
    if (target.isContentEditable) return;
    if (target.tagName === 'TEXTAREA') return;
    if (target.tagName === 'INPUT') {
      const type = ((target as HTMLInputElement).type || 'text').toLowerCase();
      if (['text', 'search', 'password', 'url', 'email', 'number'].includes(type)) {
        return;
      }
    }
  }
  e.preventDefault();
});

// Block accidental browser print/save/find/refresh/devtools/zoom/navigation hotkeys
window.addEventListener('keydown', (e) => {
  const key = e.key.toLowerCase();
  const ctrl = e.ctrlKey || e.metaKey;

  if (
    ['f3', 'f5', 'f7', 'f12', 'browserback', 'browserforward', 'browserrefresh'].includes(key)
  ) {
    e.preventDefault();
    return;
  }

  if (ctrl && !e.shiftKey && ['f', 'g', 'p', 's', 'r', 'u', 'o', '+', '=', '-', '0'].includes(key)) {
    e.preventDefault();
    return;
  }

  if (ctrl && e.shiftKey && ['i', 'j', 'c', 'r'].includes(key)) {
    e.preventDefault();
    return;
  }

  if (e.altKey && (key === 'arrowleft' || key === 'arrowright')) {
    e.preventDefault();
  }
});

// Prevent Ctrl/Cmd + mouse wheel or trackpad pinch zoom
window.addEventListener(
  'wheel',
  (e) => {
    if (e.ctrlKey || e.metaKey) {
      e.preventDefault();
    }
  },
  { passive: false },
);

// Prevent dragging files or URLs onto the window from navigating the WebView away
window.addEventListener('dragover', (e) => e.preventDefault());
window.addEventListener('drop', (e) => e.preventDefault());

ReactDOM.createRoot(document.getElementById('root')!).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);
