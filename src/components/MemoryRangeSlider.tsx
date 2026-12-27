import { useState } from 'react';

interface MemoryRangeSliderProps {
  minLimit?: number;
  maxLimit: number;
  minMaxLimit?: number;
  step?: number;
  minMb: number;
  maxMb: number;
  recommendedMaxMb?: number;
  onChange: (nextMinMb: number, nextMaxMb: number) => void;
}

function formatGb(mb: number): string {
  return `${(mb / 1024).toFixed(mb % 1024 === 0 ? 0 : 1)} GB`;
}

export function MemoryRangeSlider({
  minLimit = 512,
  maxLimit,
  minMaxLimit = 1024,
  step = 256,
  minMb,
  maxMb,
  recommendedMaxMb,
  onChange,
}: MemoryRangeSliderProps) {
  const [activeThumb, setActiveThumb] = useState<'min' | 'max' | null>(null);

  const safeMaxLimit = Math.max(minMaxLimit, maxLimit);
  const safeMax = Math.min(safeMaxLimit, Math.max(minMaxLimit, maxMb));
  const safeMin = Math.min(safeMax, Math.max(minLimit, minMb));

  const span = Math.max(1, safeMaxLimit - minLimit);
  const minPct = ((safeMin - minLimit) / span) * 100;
  const maxPct = ((safeMax - minLimit) / span) * 100;

  const recPct =
    recommendedMaxMb && recommendedMaxMb > minLimit && recommendedMaxMb < safeMaxLimit
      ? ((recommendedMaxMb - minLimit) / span) * 100
      : null;

  // Prevent thumb lock when both handles meet near the right end
  const minOnTop =
    activeThumb === 'min' ||
    (activeThumb !== 'max' && safeMin === safeMax && safeMin > minLimit + span / 2);

  const handleMinChange = (raw: number) => {
    const clamped = Math.min(safeMax, Math.max(minLimit, raw));
    onChange(clamped, safeMax);
  };

  const handleMaxChange = (raw: number) => {
    const floor = Math.max(minMaxLimit, safeMin);
    const clamped = Math.min(safeMaxLimit, Math.max(floor, raw));
    onChange(safeMin, clamped);
  };

  return (
    <div className="flex flex-col gap-3 rounded-xl border border-[var(--border-subtle)] bg-black/10 p-4">
      {/* Header value badges */}
      <div className="flex flex-wrap items-center justify-between gap-2 text-xs">
        <div className="flex items-center gap-2">
          <span className="h-2.5 w-2.5 rounded-full bg-[var(--accent)] ring-2 ring-[var(--accent)]/30" />
          <span className="font-medium text-[var(--text-secondary)]">最小堆内存 (-Xms)</span>
          <span className="rounded-md bg-[var(--accent-soft)] px-2 py-0.5 font-mono font-semibold text-[var(--accent)]">
            {safeMin} MB
          </span>
          <span className="text-[11px] text-[var(--text-secondary)]">({formatGb(safeMin)})</span>
        </div>

        <div className="flex items-center gap-2">
          <span className="text-[11px] text-[var(--text-secondary)]">({formatGb(safeMax)})</span>
          <span className="rounded-md bg-[var(--accent-soft)] px-2 py-0.5 font-mono font-semibold text-[var(--accent)]">
            {safeMax} MB
          </span>
          <span className="font-medium text-[var(--text-secondary)]">最大堆内存 (-Xmx)</span>
          <span className="h-2.5 w-2.5 rounded-full bg-[var(--accent)] ring-2 ring-[var(--accent)]/30" />
        </div>
      </div>

      {/* Unified dual-thumb track */}
      <div className="relative flex h-7 items-center">
        {/* Base full track */}
        <div className="pointer-events-none absolute inset-x-0 h-1.5 rounded-full bg-slate-400/25" />

        {/* Highlighted allocated range */}
        <div
          className="pointer-events-none absolute h-1.5 rounded-full bg-[var(--accent)] shadow-[0_0_12px_rgba(var(--accent-rgb),0.55)]"
          style={{
            left: `${minPct}%`,
            width: `${Math.max(0, maxPct - minPct)}%`,
          }}
        />

        {/* Recommended max reference marker */}
        {recPct !== null && (
          <div
            className="pointer-events-none absolute top-1/2 h-3.5 w-0.5 -translate-y-1/2 rounded-full bg-amber-400/75"
            style={{ left: `${recPct}%` }}
            title={`推荐最大内存 ${recommendedMaxMb} MB`}
          />
        )}

        {/* Left handle: Minimum heap memory */}
        <input
          type="range"
          aria-label="最小堆内存 (-Xms)"
          min={minLimit}
          max={safeMaxLimit}
          step={step}
          value={safeMin}
          onPointerDown={() => setActiveThumb('min')}
          onFocus={() => setActiveThumb('min')}
          onChange={(e) => handleMinChange(Number(e.target.value))}
          className="dual-range-input absolute inset-x-0 h-7 w-full"
          style={{ zIndex: minOnTop ? 3 : 2 }}
        />

        {/* Right handle: Maximum heap memory */}
        <input
          type="range"
          aria-label="最大堆内存 (-Xmx)"
          min={minLimit}
          max={safeMaxLimit}
          step={step}
          value={safeMax}
          onPointerDown={() => setActiveThumb('max')}
          onFocus={() => setActiveThumb('max')}
          onChange={(e) => handleMaxChange(Number(e.target.value))}
          className="dual-range-input absolute inset-x-0 h-7 w-full"
          style={{ zIndex: minOnTop ? 2 : 3 }}
        />
      </div>

      {/* Scale footer */}
      <div className="flex items-center justify-between text-[11px] text-[var(--text-secondary)]">
        <span className="font-mono">{minLimit} MB</span>
        {recommendedMaxMb && (
          <span className="flex items-center gap-1.5">
            <span className="inline-block h-2 w-0.5 rounded-full bg-amber-400/80" />
            推荐上限 {recommendedMaxMb} MB
          </span>
        )}
        <span className="font-mono">{safeMaxLimit} MB</span>
      </div>
    </div>
  );
}
