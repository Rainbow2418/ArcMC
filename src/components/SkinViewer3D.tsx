import { Pause, Play, RefreshCw, Shield, User } from 'lucide-react';
import { useCallback, useEffect, useRef, useState } from 'react';
import { api, isTauriRuntime } from '../api/tauri';
import type { AccountMeta, AccountSkinProfile } from '../types/launcher';
import { generateDefaultSkinDataUrl } from '../utils/defaultSkin';

export interface SkinViewer3DProps {
  account?: AccountMeta | null;
  width?: number;
  height?: number;
  compact?: boolean;
  showControls?: boolean;
}

type AnimMode = 'idle' | 'walk' | 'paused';

function supportsWebGL(): boolean {
  if (typeof document === 'undefined' || typeof WebGLRenderingContext === 'undefined') {
    return false;
  }
  try {
    const c = document.createElement('canvas');
    return Boolean(c.getContext('webgl2') || c.getContext('webgl'));
  } catch {
    return false;
  }
}

export function SkinViewer3D({
  account,
  width = 180,
  height = 240,
  compact = false,
  showControls = false,
}: SkinViewer3DProps) {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const [profile, setProfile] = useState<AccountSkinProfile | null>(null);
  const [loading, setLoading] = useState(false);
  const [webglOk] = useState(() => supportsWebGL());
  const [animMode, setAnimMode] = useState<AnimMode>(() => {
    if (
      typeof window !== 'undefined' &&
      typeof window.matchMedia === 'function' &&
      window.matchMedia('(prefers-reduced-motion: reduce)').matches
    ) {
      return 'paused';
    }
    return 'idle';
  });
  const [showCape, setShowCape] = useState(true);

  const loadSkin = useCallback(
    async (forceRefresh = false) => {
      if (!account) {
        setProfile(null);
        return;
      }
      if (!isTauriRuntime() || typeof api.fetchAccountSkin !== 'function') {
        setProfile({
          accountId: account.id,
          skinDataUrl: null,
          capeDataUrl: null,
          slim: false,
          source: 'default',
          fetchedAt: 0,
        });
        return;
      }
      setLoading(true);
      try {
        const res = await api.fetchAccountSkin(account.id, forceRefresh);
        setProfile(res);
      } catch {
        setProfile({
          accountId: account.id,
          skinDataUrl: null,
          capeDataUrl: null,
          slim: false,
          source: 'default',
          fetchedAt: 0,
        });
      } finally {
        setLoading(false);
      }
    },
    [account?.id, account?.customSkinPath, account?.customSkinSlim],
  );

  useEffect(() => {
    loadSkin(false);
  }, [loadSkin]);

  useEffect(() => {
    if (!webglOk || !account || !canvasRef.current) return;
    let disposed = false;
    let viewerInstance: { dispose: () => void } | null = null;

    (async () => {
      try {
        const skinview = await import('skinview3d');
        if (disposed || !canvasRef.current) return;
        const slim = profile?.slim ?? false;
        const skinSrc = profile?.skinDataUrl || generateDefaultSkinDataUrl(slim);
        if (!skinSrc) return;

        const viewer = new skinview.SkinViewer({
          canvas: canvasRef.current,
          width,
          height,
          skin: skinSrc,
          model: slim ? 'slim' : 'default',
        });
        viewer.zoom = compact ? 0.85 : 0.82;
        viewer.globalLight.intensity = 2.6;
        viewer.cameraLight.intensity = 0.8;
        viewer.camera.position.set(16, 6, 36);
        viewer.adjustCameraDistance();
        viewer.controls.update();
        if (profile?.capeDataUrl && showCape) {
          await viewer.loadCape(profile.capeDataUrl);
        } else {
          viewer.resetCape();
        }
        if (animMode === 'idle') {
          viewer.animation = new skinview.IdleAnimation();
        } else if (animMode === 'walk') {
          const walk = new skinview.WalkingAnimation();
          walk.speed = 0.7;
          viewer.animation = walk;
        } else {
          viewer.animation = null;
        }
        viewerInstance = viewer;
      } catch {
        // Fallback silently if WebGL context creation fails
      }
    })();

    return () => {
      disposed = true;
      viewerInstance?.dispose();
    };
  }, [webglOk, account, profile, width, height, compact, animMode, showCape]);

  const cycleAnimation = () => {
    setAnimMode((prev) => (prev === 'idle' ? 'walk' : prev === 'walk' ? 'paused' : 'idle'));
  };

  if (!account) {
    return (
      <div
        style={{ width, height }}
        className="flex flex-col items-center justify-center gap-2 rounded-2xl border border-dashed border-[var(--border-subtle)] bg-black/15 text-center text-xs text-[var(--text-secondary)]"
      >
        <User className="h-7 w-7 opacity-40" />
        <span>未选择账号</span>
      </div>
    );
  }

  return (
    <div className="flex flex-col items-center gap-2">
      <div
        style={{ width, height }}
        className="relative flex items-center justify-center overflow-hidden rounded-2xl border border-[var(--border-subtle)] bg-black/20"
      >
        {webglOk ? (
          <canvas
            ref={canvasRef}
            width={width}
            height={height}
            title="拖拽可旋转 3D 皮肤模型"
            className="cursor-grab active:cursor-grabbing"
          />
        ) : (
          <div className="flex flex-col items-center justify-center gap-2 p-3 text-center">
            <div
              className="flex h-14 w-14 items-center justify-center rounded-2xl text-xl font-extrabold text-white shadow-lg"
              style={{ background: 'var(--accent)' }}
            >
              {account.username.slice(0, 1).toUpperCase()}
            </div>
            <div className="max-w-full truncate text-xs font-bold">{account.username}</div>
            <div className="flex flex-wrap items-center justify-center gap-1">
              <span className="rounded bg-white/10 px-1.5 py-0.5 text-[10px] text-[var(--text-secondary)]">
                {profile?.slim ? 'Alex 纤细' : 'Steve 经典'}
              </span>
              {profile?.capeDataUrl && (
                <span className="rounded bg-[var(--accent-soft)] px-1.5 py-0.5 text-[10px] text-[var(--accent)]">
                  含披风
                </span>
              )}
            </div>
          </div>
        )}

        {loading && (
          <div className="pointer-events-none absolute right-2 top-2 rounded-md bg-black/55 px-1.5 py-0.5 text-[10px] text-[var(--text-secondary)]">
            加载中...
          </div>
        )}
      </div>

      {showControls && (
        <div className="flex flex-wrap items-center justify-center gap-1.5">
          <button
            type="button"
            onClick={cycleAnimation}
            className="flex items-center gap-1 rounded-lg border border-[var(--border-subtle)] px-2 py-1 text-[11px] font-medium hover:border-[var(--accent)]"
          >
            {animMode === 'paused' ? (
              <Play className="h-3 w-3" />
            ) : (
              <Pause className="h-3 w-3" />
            )}
            <span>{animMode === 'idle' ? '待机' : animMode === 'walk' ? '行走' : '暂停'}</span>
          </button>

          {profile?.capeDataUrl && (
            <button
              type="button"
              onClick={() => setShowCape((v) => !v)}
              className={`flex items-center gap-1 rounded-lg border px-2 py-1 text-[11px] font-medium transition ${
                showCape
                  ? 'border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--accent)]'
                  : 'border-[var(--border-subtle)] text-[var(--text-secondary)]'
              }`}
            >
              <Shield className="h-3 w-3" />
              <span>{showCape ? '隐藏披风' : '显示披风'}</span>
            </button>
          )}

          <button
            type="button"
            disabled={loading}
            onClick={() => loadSkin(true)}
            className="flex items-center gap-1 rounded-lg border border-[var(--border-subtle)] px-2 py-1 text-[11px] font-medium hover:border-[var(--accent)] disabled:opacity-50"
          >
            <RefreshCw className={`h-3 w-3 ${loading ? 'animate-spin' : ''}`} />
            <span>刷新皮肤</span>
          </button>
        </div>
      )}
    </div>
  );
}
