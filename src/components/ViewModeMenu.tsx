import { ChevronDown, type LucideIcon } from 'lucide-react';
import { useCallback, useEffect, useId, useLayoutEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';

export interface ViewModeOption<T extends string> {
  id: T;
  label: string;
  hint?: string;
  icon: LucideIcon;
}

export function usePersistedViewMode<T extends string>(
  storageKey: string,
  defaultValue: T,
  validValues: readonly T[],
): [T, (next: T) => void] {
  const [value, setValue] = useState<T>(() => {
    try {
      const saved = window.localStorage.getItem(storageKey);
      if (saved && (validValues as readonly string[]).includes(saved)) {
        return saved as T;
      }
    } catch {
      // Ignore storage access errors in restricted environments
    }
    return defaultValue;
  });

  const updateValue = (next: T) => {
    setValue(next);
    try {
      window.localStorage.setItem(storageKey, next);
    } catch {
      // Ignore storage quota/access errors
    }
  };

  return [value, updateValue];
}

interface ViewModeMenuProps<T extends string> {
  value: T;
  options: readonly ViewModeOption<T>[];
  onChange: (next: T) => void;
  label?: string;
  align?: 'left' | 'right';
}

export function ViewModeMenu<T extends string>({
  value,
  options,
  onChange,
  label = '查看',
  align = 'right',
}: ViewModeMenuProps<T>) {
  const [open, setOpen] = useState(false);
  const [menuPos, setMenuPos] = useState<{ top: number; left?: number; right?: number } | null>(
    null,
  );
  const containerRef = useRef<HTMLDivElement>(null);
  const triggerRef = useRef<HTMLButtonElement>(null);
  const menuRef = useRef<HTMLDivElement>(null);
  const itemRefs = useRef<Array<HTMLButtonElement | null>>([]);
  const menuId = useId();

  const activeOption = options.find((o) => o.id === value) ?? options[0];
  const ActiveIcon = activeOption?.icon;

  const updatePosition = useCallback(() => {
    const rect = triggerRef.current?.getBoundingClientRect();
    if (!rect) return;
    const menuHeight = menuRef.current?.offsetHeight || 200;
    const spaceBelow = window.innerHeight - rect.bottom;
    const top =
      spaceBelow < menuHeight + 12 && rect.top > menuHeight + 12
        ? Math.max(8, rect.top - menuHeight - 6)
        : rect.bottom + 6;
    if (align === 'right') {
      setMenuPos({
        top,
        right: Math.max(8, window.innerWidth - rect.right),
      });
    } else {
      setMenuPos({
        top,
        left: Math.max(8, rect.left),
      });
    }
  }, [align]);

  useLayoutEffect(() => {
    if (!open) {
      setMenuPos(null);
      return;
    }
    updatePosition();
    window.addEventListener('resize', updatePosition);
    window.addEventListener('scroll', updatePosition, true);
    return () => {
      window.removeEventListener('resize', updatePosition);
      window.removeEventListener('scroll', updatePosition, true);
    };
  }, [open, updatePosition]);

  useEffect(() => {
    if (!open) return;
    const handlePointerDown = (e: PointerEvent) => {
      const target = e.target as Node;
      if (containerRef.current?.contains(target) || menuRef.current?.contains(target)) {
        return;
      }
      setOpen(false);
    };
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.preventDefault();
        setOpen(false);
        triggerRef.current?.focus();
      }
    };
    document.addEventListener('pointerdown', handlePointerDown);
    document.addEventListener('keydown', handleKeyDown);
    return () => {
      document.removeEventListener('pointerdown', handlePointerDown);
      document.removeEventListener('keydown', handleKeyDown);
    };
  }, [open]);

  const focusItemAt = (index: number) => {
    const count = options.length;
    if (count === 0) return;
    const normalized = ((index % count) + count) % count;
    itemRefs.current[normalized]?.focus();
  };

  const handleTriggerKeyDown = (e: React.KeyboardEvent<HTMLButtonElement>) => {
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      if (!open) {
        setOpen(true);
        requestAnimationFrame(() => focusItemAt(0));
      } else {
        focusItemAt(0);
      }
    }
  };

  const handleItemKeyDown = (e: React.KeyboardEvent<HTMLButtonElement>, idx: number) => {
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      focusItemAt(idx + 1);
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      focusItemAt(idx - 1);
    } else if (e.key === 'Home') {
      e.preventDefault();
      focusItemAt(0);
    } else if (e.key === 'End') {
      e.preventDefault();
      focusItemAt(options.length - 1);
    }
  };

  return (
    <div ref={containerRef} className="relative inline-block">
      <button
        ref={triggerRef}
        type="button"
        aria-haspopup="menu"
        aria-expanded={open}
        aria-controls={open ? menuId : undefined}
        title={`当前视图：${activeOption?.label ?? label}`}
        onClick={() => setOpen((prev) => !prev)}
        onKeyDown={handleTriggerKeyDown}
        className={`flex items-center gap-1.5 rounded-xl border px-3 py-1.5 text-xs font-medium transition ${
          open
            ? 'border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--accent)]'
            : 'border-[var(--border-subtle)] bg-black/15 text-[var(--text-primary)] hover:border-[var(--accent)]'
        }`}
      >
        {ActiveIcon && <ActiveIcon className="h-3.5 w-3.5 text-[var(--accent)]" />}
        <span>{label}</span>
        <span className="hidden text-[11px] text-[var(--text-secondary)] sm:inline">
          · {activeOption?.label}
        </span>
        <ChevronDown
          className={`h-3.5 w-3.5 text-[var(--text-secondary)] transition-transform duration-150 ${
            open ? 'rotate-180' : ''
          }`}
        />
      </button>

      {open &&
        menuPos &&
        createPortal(
          <div
            ref={menuRef}
            id={menuId}
            role="menu"
            aria-label="切换查看方式"
            style={{
              top: menuPos.top,
              left: menuPos.left,
              right: menuPos.right,
            }}
            className="menu-pop-enter fixed z-[60] min-w-[196px] rounded-xl border border-[var(--border-subtle)] bg-[rgba(var(--surface-elevated-rgb),0.96)] p-1.5 shadow-2xl backdrop-blur-xl"
          >
            {options.map((opt, idx) => {
              const selected = opt.id === value;
              const Icon = opt.icon;
              return (
                <button
                  key={opt.id}
                  ref={(el) => {
                    itemRefs.current[idx] = el;
                  }}
                  type="button"
                  role="menuitemradio"
                  aria-checked={selected}
                  onClick={() => {
                    onChange(opt.id);
                    setOpen(false);
                    triggerRef.current?.focus();
                  }}
                  onKeyDown={(e) => handleItemKeyDown(e, idx)}
                  className={`flex w-full items-center gap-2 rounded-lg px-2.5 py-1.5 text-left text-xs transition ${
                    selected
                      ? 'bg-[var(--accent-soft)] font-semibold text-[var(--accent)]'
                      : 'text-[var(--text-primary)] hover:bg-white/10'
                  }`}
                >
                  <span className="flex w-3 shrink-0 items-center justify-center">
                    {selected && (
                      <span className="h-1.5 w-1.5 rounded-full bg-[var(--accent)]" />
                    )}
                  </span>
                  <Icon className="h-3.5 w-3.5 shrink-0" />
                  <span className="flex-1 truncate">{opt.label}</span>
                  {opt.hint && (
                    <span className="ml-2 text-[10px] text-[var(--text-secondary)]">
                      {opt.hint}
                    </span>
                  )}
                </button>
              );
            })}
          </div>,
          document.body,
        )}
    </div>
  );
}
