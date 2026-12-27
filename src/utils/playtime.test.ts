import { describe, expect, it } from 'vitest';
import { formatLastPlayed, formatPlaytime } from './playtime';

describe('playtime formatters', () => {
  it('formats total playtime across zero, sub-minute, minutes, and hours', () => {
    expect(formatPlaytime(0)).toBe('尚未游玩');
    expect(formatPlaytime(45)).toBe('不足 1 分钟');
    expect(formatPlaytime(60)).toBe('1 分钟');
    expect(formatPlaytime(3600)).toBe('1 小时');
    expect(formatPlaytime(5400)).toBe('1 小时 30 分钟');
  });

  it('formats last played timestamp across relative ranges and dates', () => {
    const nowMs = 1_798_386_000_000;
    const nowSec = Math.floor(nowMs / 1000);

    expect(formatLastPlayed(null, nowMs)).toBe('从未启动');
    expect(formatLastPlayed(nowSec - 20, nowMs)).toBe('刚刚');
    expect(formatLastPlayed(nowSec - 1800, nowMs)).toBe('30 分钟前');
    expect(formatLastPlayed(nowSec - 7200, nowMs)).toBe('2 小时前');
    expect(formatLastPlayed(nowSec - 86400 * 3, nowMs)).toBe('3 天前');

    const oldTs = nowSec - 86400 * 14;
    const expectedDate = new Date(oldTs * 1000);
    const expectedStr = `${expectedDate.getFullYear()}-${String(expectedDate.getMonth() + 1).padStart(2, '0')}-${String(expectedDate.getDate()).padStart(2, '0')}`;
    expect(formatLastPlayed(oldTs, nowMs)).toBe(expectedStr);
  });
});
