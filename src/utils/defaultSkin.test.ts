import { describe, expect, it } from 'vitest';
import { renderDefaultSkinPixels } from './defaultSkin';

const SKIN_SIZE = 64;

function pixelAt(buf: Uint8ClampedArray, x: number, y: number): [number, number, number, number] {
  const idx = (y * SKIN_SIZE + x) * 4;
  return [buf[idx], buf[idx + 1], buf[idx + 2], buf[idx + 3]];
}

function assertBoxOpaque(
  buf: Uint8ClampedArray,
  u: number,
  v: number,
  w: number,
  h: number,
  d: number,
) {
  // Top & Bottom
  for (let y = v; y < v + d; y += 1) {
    for (let x = u + d; x < u + d + 2 * w; x += 1) {
      expect(pixelAt(buf, x, y)[3], `opaque top/bottom at (${x},${y})`).toBe(255);
    }
  }
  // Left + Front + Right + Back strip
  for (let y = v + d; y < v + d + h; y += 1) {
    for (let x = u; x < u + 2 * (d + w); x += 1) {
      expect(pixelAt(buf, x, y)[3], `opaque side strip at (${x},${y})`).toBe(255);
    }
  }
}

describe('renderDefaultSkinPixels', () => {
  it.each([true, false])(
    'covers all 6 UV faces of every body part with opaque pixels (slim=%s)',
    (slim) => {
      const buf = renderDefaultSkinPixels(slim);
      expect(buf.length).toBe(64 * 64 * 4);

      const armW = slim ? 3 : 4;
      assertBoxOpaque(buf, 0, 0, 8, 8, 8); // Head
      assertBoxOpaque(buf, 16, 16, 8, 12, 4); // Body
      assertBoxOpaque(buf, 40, 16, armW, 12, 4); // Right Arm
      assertBoxOpaque(buf, 32, 48, armW, 12, 4); // Left Arm
      assertBoxOpaque(buf, 0, 16, 4, 12, 4); // Right Leg
      assertBoxOpaque(buf, 16, 48, 4, 12, 4); // Left Leg
    },
  );

  it('renders facial features, full Alex back hair, and accurate hand/shoe caps', () => {
    const alex = renderDefaultSkinPixels(true);
    // Eye sclera at (9,12) is white, iris at (10,12) is green
    expect(pixelAt(alex, 9, 12)).toEqual([255, 255, 255, 255]);
    expect(pixelAt(alex, 10, 12)).toEqual([0x3e, 0x7d, 0x3b, 255]);
    // Back of Alex head bottom row (24..31, 15) is covered by orange hair, not skin
    const skinTone = pixelAt(alex, 10, 13);
    expect(pixelAt(alex, 26, 15)).not.toEqual(skinTone);

    // Hand bottom cap (u+4+armW, v) = (47, 16) is skin shadow, not green shirt
    const shirtTone = pixelAt(alex, 44, 16);
    expect(pixelAt(alex, 47, 16)).not.toEqual(shirtTone);

    // Shoe bottom sole (u+8, v) = (8, 16) is dark sole, not pants color
    const pantsTone = pixelAt(alex, 4, 16);
    expect(pixelAt(alex, 8, 16)).not.toEqual(pantsTone);

    const steve = renderDefaultSkinPixels(false);
    // Steve eyes at (9,12) white + (10,12) indigo
    expect(pixelAt(steve, 9, 12)).toEqual([255, 255, 255, 255]);
    expect(pixelAt(steve, 10, 12)).toEqual([0x45, 0x42, 0x9e, 255]);
  });
});
