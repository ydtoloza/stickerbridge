const { execFile } = require('node:child_process');
const { promisify } = require('node:util');
const fs = require('node:fs/promises');
const os = require('node:os');
const path = require('node:path');
const sharp = require('sharp');

const run = promisify(execFile);

// Any image/gif/apng/mp4 -> 512x512 webp (animated if the source is), the format WhatsApp stickers use.
async function toWebp(buffer, { apng = false } = {}) {
  // ffmpeg can't decode animated webp (Discord serves many GIFs/stickers like that); sharp can.
  if (buffer.toString('ascii', 8, 12) === 'WEBP') {
    return sharp(buffer, { animated: true })
      .resize(512, 512, { fit: 'contain', background: { r: 0, g: 0, b: 0, alpha: 0 } })
      .webp({ quality: 50, loop: 0 })
      .toBuffer();
  }
  const dir = await fs.mkdtemp(path.join(os.tmpdir(), 'sticker-'));
  const input = path.join(dir, 'in');
  const output = path.join(dir, 'out.webp');
  try {
    await fs.writeFile(input, buffer);
    const vf = 'fps=15,scale=512:512:force_original_aspect_ratio=decrease,format=rgba,' +
      'pad=512:512:(ow-iw)/2:(oh-ih)/2:color=0x00000000';
    // shortcut: fixed quality/6s cap; if WhatsApp rejects big animated stickers (>~500KB), lower -q:v or fps.
    await run('ffmpeg', ['-y', ...(apng ? ['-f', 'apng'] : []), '-i', input, '-t', '6', '-vf', vf,
      '-c:v', 'libwebp', '-lossless', '0', '-q:v', '50', '-loop', '0', '-an', output]);
    return await fs.readFile(output);
  } finally {
    await fs.rm(dir, { recursive: true, force: true });
  }
}

module.exports = { toWebp };
