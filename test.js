// Self-check: GIF animado y webp animado deben salir como webp animado de 512x512.
const assert = require('node:assert');
const { execFileSync } = require('node:child_process');
const { toWebp } = require('./convert');

const fs = require('node:fs');
const path = require('node:path');
const os = require('node:os');

// webp has to go through a file: ffmpeg can't fix up its header when writing to a pipe.
function src(fmt) {
  const file = path.join(os.tmpdir(), `sticker-test.${fmt}`);
  execFileSync('ffmpeg', ['-y', '-v', 'error', '-f', 'lavfi', '-i', 'testsrc=size=300x200:rate=10:duration=1',
    ...(fmt === 'webp' ? ['-c:v', 'libwebp', '-loop', '0'] : []), file]);
  const buf = fs.readFileSync(file);
  fs.rmSync(file);
  return buf;
}

function check(name, webp) {
  assert.equal(webp.toString('ascii', 0, 4), 'RIFF', name);
  assert.equal(webp.toString('ascii', 8, 12), 'WEBP', name);
  assert.ok(webp.includes(Buffer.from('ANIM')), `${name}: debería ser animado`);
  // VP8X header: canvas width-1 / height-1 as 24-bit little endian
  assert.equal(webp.readUIntLE(24, 3) + 1, 512, name);
  assert.equal(webp.readUIntLE(27, 3) + 1, 512, name);
  console.log('ok', name, webp.length, 'bytes, 512x512 animado');
}

(async () => {
  check('gif', await toWebp(src('gif')));
  check('webp', await toWebp(src('webp')));
})();
