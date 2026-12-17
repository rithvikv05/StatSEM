import React from 'react';
import { useStore } from '../store';
import TabBar from './TabBar';
import { startWindowDrag } from '../utils/window-drag';

export const TitleBar: React.FC = () => {
  const { theme, toggleTheme, openSettings } = useStore();

  return (
    <header className="titlebar window-drag" id="titlebar" data-window-drag-surface onMouseDown={startWindowDrag}>
      {/* AppKit controls this space through native fullscreen notifications. */}
      <div className="titlebar__left no-drag">
        <div className="titlebar__traffic-light-space" aria-hidden="true" />
      </div>

      {/* ─── Center Section: Browser / VSCode Tabs ─── */}
      <div className="titlebar__center no-drag" data-window-drag-surface>
        <TabBar />
      </div>

      {/* ─── Right Section: Actions & User ─── */}
      <div className="titlebar__right no-drag" data-window-drag-surface>
        <button
          className="icon-btn"
          id="theme-toggle-btn"
          title={`Switch to ${theme === 'light' ? 'Dark' : 'Light'} Mode`}
          type="button"
          onClick={toggleTheme}
        >
          <span className="material-symbols-outlined">
            {theme === 'light' ? 'dark_mode' : 'light_mode'}
          </span>
        </button>
        <button className="icon-btn" title="Settings" type="button" onClick={() => openSettings('about')}>
          <span className="material-symbols-outlined">settings</span>
        </button>

      </div>
    </header>
  );
};

export default TitleBar;
