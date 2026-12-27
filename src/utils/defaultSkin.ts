const SKIN_SIZE = 64;

function hexToRgba(hex: string): [number, number, number, number] {
  const clean = hex.startsWith('#') ? hex.slice(1) : hex;
  const num = Number.parseInt(clean, 16);
  return [(num >> 16) & 0xff, (num >> 8) & 0xff, num & 0xff, 255];
}

function createPixelPainter(buf: Uint8ClampedArray) {
  const fillRect = (x: number, y: number, w: number, h: number, hex: string) => {
    const [r, g, b, a] = hexToRgba(hex);
    const x0 = Math.max(0, x);
    const y0 = Math.max(0, y);
    const x1 = Math.min(SKIN_SIZE, x + w);
    const y1 = Math.min(SKIN_SIZE, y + h);
    for (let py = y0; py < y1; py += 1) {
      for (let px = x0; px < x1; px += 1) {
        const idx = (py * SKIN_SIZE + px) * 4;
        buf[idx] = r;
        buf[idx + 1] = g;
        buf[idx + 2] = b;
        buf[idx + 3] = a;
      }
    }
  };

  /** Fill all 6 UV faces of a Minecraft skin box matching skinview3d's setSkinUVs(u, v, w, h, d). */
  const fillBoxBase = (u: number, v: number, w: number, h: number, d: number, hex: string) => {
    fillRect(u + d, v, w, d, hex); // top
    fillRect(u + d + w, v, w, d, hex); // bottom
    fillRect(u, v + d, 2 * (d + w), h, hex); // left + front + right + back
  };

  return { fillRect, fillBoxBase };
}

/**
 * Render a pixel-accurate 64x64 RGBA Minecraft Steve (`slim = false`) or Alex (`slim = true`)
 * base skin matching Mojang & skinview3d UV layouts.
 */
export function renderDefaultSkinPixels(slim: boolean): Uint8ClampedArray {
  const buf = new Uint8ClampedArray(SKIN_SIZE * SKIN_SIZE * 4);
  const { fillRect, fillBoxBase } = createPixelPainter(buf);

  const skinColor = slim ? '#f3c9a6' : '#e5b892';
  const skinShadow = slim ? '#dfae87' : '#cf9d76';
  const hairColor = slim ? '#d97724' : '#4a321f';
  const hairLight = slim ? '#e98f3a' : '#5e412a';
  const hairDark = slim ? '#b65b14' : '#362314';
  const shirtColor = slim ? '#4aa35a' : '#25a5b8';
  const shirtShade = slim ? '#3b8b49' : '#1b8597';
  const shirtLight = slim ? '#61ba71' : '#38bcd0';
  const pantsColor = slim ? '#5b4b3a' : '#2d4587';
  const pantsShade = slim ? '#473a2d' : '#22356b';
  const shoeColor = '#3a3a42';
  const shoeSole = '#26262c';

  // 1. Head (u=0, v=0, w=8, h=8, d=8)
  fillBoxBase(0, 0, 8, 8, 8, skinColor);
  // Top (8,0,8,8) full hair with texture variation
  fillRect(8, 0, 8, 8, hairColor);
  fillRect(9, 1, 2, 2, hairLight);
  fillRect(13, 3, 2, 2, hairDark);
  fillRect(10, 5, 3, 2, hairLight);
  // Bottom (16,0,8,8) chin shadow
  fillRect(16, 0, 8, 8, skinShadow);

  if (slim) {
    // Back (24,8,8,8): full long orange hair
    fillRect(24, 8, 8, 8, hairColor);
    fillRect(25, 9, 2, 5, hairLight);
    fillRect(29, 10, 2, 5, hairDark);

    // Right side (0,8,8,8): front edge at x=7, back edge at x=0 -> cascade toward back
    fillRect(0, 8, 8, 2, hairColor);
    fillRect(0, 10, 5, 2, hairColor);
    fillRect(0, 12, 3, 3, hairColor);
    fillRect(0, 15, 2, 1, hairDark);
    fillRect(1, 10, 2, 2, hairLight);

    // Left side (16,8,8,8): front edge at x=16, back edge at x=23 -> cascade toward back
    fillRect(16, 8, 8, 2, hairColor);
    fillRect(19, 10, 5, 2, hairColor);
    fillRect(21, 12, 3, 3, hairColor);
    fillRect(22, 15, 2, 1, hairDark);
    fillRect(21, 10, 2, 2, hairLight);

    // Front face (8,8,8,8): side-swept bangs
    fillRect(8, 8, 8, 2, hairColor);
    fillRect(8, 10, 2, 1, hairColor);
    fillRect(13, 10, 3, 1, hairColor);
    fillRect(10, 9, 2, 1, hairLight);
    // Subtle brows
    fillRect(9, 11, 2, 1, hairDark);
    fillRect(13, 11, 2, 1, hairDark);
    // Eyes
    fillRect(9, 12, 1, 1, '#ffffff');
    fillRect(14, 12, 1, 1, '#ffffff');
    fillRect(10, 12, 1, 1, '#3e7d3b');
    fillRect(13, 12, 1, 1, '#3e7d3b');
    // Nose & mouth
    fillRect(11, 13, 2, 1, skinShadow);
    fillRect(11, 14, 2, 1, '#c98870');
  } else {
    // Back (24,8,8,8): Steve 6px dark hair + 2px nape
    fillRect(24, 8, 8, 6, hairColor);
    fillRect(25, 9, 2, 3, hairLight);
    fillRect(29, 10, 2, 3, hairDark);
    fillRect(24, 14, 8, 2, skinShadow);

    // Right side (0,8,8,8): front edge at x=7, back edge at x=0
    fillRect(0, 8, 8, 2, hairColor);
    fillRect(0, 10, 4, 4, hairColor);
    fillRect(4, 10, 1, 2, hairDark);

    // Left side (16,8,8,8): front edge at x=16, back edge at x=23
    fillRect(16, 8, 8, 2, hairColor);
    fillRect(20, 10, 4, 4, hairColor);
    fillRect(19, 10, 1, 2, hairDark);

    // Front face (8,8,8,8): classic Steve hairline
    fillRect(8, 8, 8, 2, hairColor);
    fillRect(8, 10, 1, 1, hairColor);
    fillRect(15, 10, 1, 1, hairColor);
    // Subtle brows
    fillRect(9, 11, 2, 1, hairDark);
    fillRect(13, 11, 2, 1, hairDark);
    // Eyes
    fillRect(9, 12, 1, 1, '#ffffff');
    fillRect(14, 12, 1, 1, '#ffffff');
    fillRect(10, 12, 1, 1, '#45429e');
    fillRect(13, 12, 1, 1, '#45429e');
    // Nose & classic smile/goatee
    fillRect(11, 13, 2, 1, skinShadow);
    fillRect(10, 14, 4, 1, '#7c4c34');
    fillRect(11, 15, 2, 1, '#7c4c34');
  }

  // 2. Body (u=16, v=16, w=8, h=12, d=4)
  fillBoxBase(16, 16, 8, 12, 4, shirtColor);
  fillRect(20, 16, 8, 4, shirtColor); // top
  fillRect(23, 16, 2, 2, skinColor); // collar top
  fillRect(28, 16, 8, 4, pantsColor); // bottom
  // Vertical shading on body
  fillRect(16, 20, 4, 12, shirtShade);
  fillRect(28, 20, 4, 12, shirtShade);
  fillRect(21, 22, 6, 6, shirtLight);
  // V-neck skin notch on front (front is 20..28, 20..32)
  fillRect(22, 20, 4, 1, skinColor);
  fillRect(23, 21, 2, 1, skinColor);
  if (slim) {
    // Alex belt & subtle buckle
    fillRect(16, 30, 24, 1, '#6c4f37');
    fillRect(23, 30, 2, 1, '#b6976c');
    fillRect(16, 31, 24, 1, shirtShade);
  } else {
    fillRect(16, 30, 24, 2, shirtShade);
  }

  // 3. Arms: Right Arm (u=40, v=16) & Left Arm (u=32, v=48)
  // Exact strip width is 2 * (d + w) = 2 * (4 + armW): 14 for slim, 16 for classic.
  const armW = slim ? 3 : 4;
  const armStripW = 2 * (4 + armW);
  const sleeveH = slim ? 5 : 4;
  const paintArm = (u: number, v: number) => {
    fillBoxBase(u, v, armW, 12, 4, skinColor);
    // Shoulder cap (top) = shirt; hand cap (bottom) = skinShadow
    fillRect(u + 4, v, armW, 4, shirtColor);
    fillRect(u + 4 + armW, v, armW, 4, skinShadow);
    // Upper sleeve
    fillRect(u, v + 4, armStripW, sleeveH, shirtColor);
    fillRect(u, v + 4 + sleeveH - 1, armStripW, 1, shirtShade);
    // Subtle wrist/knuckle shading near bottom of forearm
    fillRect(u, v + 15, armStripW, 1, skinShadow);
  };
  paintArm(40, 16);
  paintArm(32, 48);

  // 4. Legs: Right Leg (u=0, v=16) & Left Leg (u=16, v=48), w=4, h=12, d=4
  const paintLeg = (u: number, v: number) => {
    fillBoxBase(u, v, 4, 12, 4, pantsColor);
    fillRect(u + 4, v, 4, 4, pantsColor); // top
    fillRect(u + 8, v, 4, 4, shoeSole); // bottom (shoe sole)
    fillRect(u, v + 4, 16, 1, pantsShade); // waist shadow
    fillRect(u, v + 13, 16, 1, pantsShade); // cuff
    fillRect(u, v + 14, 16, 2, shoeColor); // shoes
    fillRect(u, v + 15, 16, 1, shoeSole); // sole rim
  };
  paintLeg(0, 16);
  paintLeg(16, 48);

  return buf;
}

export function generateDefaultSkinDataUrl(slim: boolean): string | null {
  if (typeof document === 'undefined') return null;
  const canvas = document.createElement('canvas');
  canvas.width = SKIN_SIZE;
  canvas.height = SKIN_SIZE;
  let ctx: CanvasRenderingContext2D | null = null;
  try {
    ctx = canvas.getContext('2d');
  } catch {
    return null;
  }
  if (!ctx) return null;

  const pixels = renderDefaultSkinPixels(slim);
  const imgData = ctx.createImageData(SKIN_SIZE, SKIN_SIZE);
  imgData.data.set(pixels);
  ctx.putImageData(imgData, 0, 0);

  try {
    return canvas.toDataURL('image/png');
  } catch {
    return null;
  }
}
