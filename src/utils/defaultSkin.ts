export function generateDefaultSkinDataUrl(slim: boolean): string | null {
  if (typeof document === 'undefined') return null;
  const canvas = document.createElement('canvas');
  canvas.width = 64;
  canvas.height = 64;
  let ctx: CanvasRenderingContext2D | null = null;
  try {
    ctx = canvas.getContext('2d');
  } catch {
    return null;
  }
  if (!ctx) return null;

  const skinColor = '#f0c4a0';
  const hairColor = slim ? '#d97724' : '#4a321f';
  const shirtColor = slim ? '#4aa35a' : '#25a5b8';
  const pantsColor = slim ? '#5b4b3a' : '#2d4587';
  const shoeColor = '#3a3a42';

  // Head (0..32, 0..16)
  ctx.fillStyle = skinColor;
  ctx.fillRect(0, 0, 32, 16);
  // Hair top & sides
  ctx.fillStyle = hairColor;
  ctx.fillRect(8, 0, 8, 8);
  ctx.fillRect(0, 8, 8, 3);
  ctx.fillRect(16, 8, 16, 4);
  ctx.fillRect(8, 8, 8, 2);
  // Eyes
  ctx.fillStyle = '#ffffff';
  ctx.fillRect(9, 12, 2, 1);
  ctx.fillRect(13, 12, 2, 1);
  ctx.fillStyle = slim ? '#3b7a3e' : '#3a4f9c';
  ctx.fillRect(10, 12, 1, 1);
  ctx.fillRect(13, 12, 1, 1);

  // Body (16..40, 16..32)
  ctx.fillStyle = shirtColor;
  ctx.fillRect(16, 16, 24, 16);

  // Right Arm (40..56, 16..32) & Left Arm (32..48, 48..64)
  const armW = slim ? 3 : 4;
  ctx.fillStyle = shirtColor;
  ctx.fillRect(40, 16, armW * 4, 8);
  ctx.fillRect(32, 48, armW * 4, 8);
  ctx.fillStyle = skinColor;
  ctx.fillRect(40, 24, armW * 4, 8);
  ctx.fillRect(32, 56, armW * 4, 8);

  // Right Leg (0..16, 16..32) & Left Leg (16..32, 48..64)
  ctx.fillStyle = pantsColor;
  ctx.fillRect(0, 16, 16, 14);
  ctx.fillRect(16, 48, 16, 14);
  ctx.fillStyle = shoeColor;
  ctx.fillRect(0, 30, 16, 2);
  ctx.fillRect(16, 62, 16, 2);

  try {
    return canvas.toDataURL('image/png');
  } catch {
    return null;
  }
}
