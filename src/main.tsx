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

// Block accidental browser print/save/navigation hotkeys
window.addEventListener('keydown', (e) => {
  const key = e.key.toLowerCase();
  if ((e.ctrlKey || e.metaKey) && (key === 'p' || key === 's')) {
    e.preventDefault();
  }
  if (e.altKey && (key === 'arrowleft' || key === 'arrowright')) {
    e.preventDefault();
  }
});

ReactDOM.createRoot(document.getElementById('root')!).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>,
);
