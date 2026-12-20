// Run after tools/art/export.py. Validate both glTF and the instance arrays.
import { readFile } from 'node:fs/promises';
import assert from 'node:assert/strict';
import { validateBytes } from 'gltf-validator';
const path = 'dist/v2/RainyNight-Avenue.glb';
const bytes = await readFile(path);
const report = await validateBytes(new Uint8Array(bytes), { maxIssues: 5000 });
const { numErrors, numWarnings, messages } = report.issues;
console.log(numErrors, 'errors', numWarnings, 'warnings', [...new Set(messages.map((m) => m.code))]);
for (const message of messages.filter((x) => x.severity <= 1).slice(0, 3)) console.log(message);
assert.equal(numErrors, 0);
const jsonSize = bytes.readUInt32LE(12);
const gltf = JSON.parse(bytes.subarray(20, 20 + jsonSize));
assert.equal(gltf.cameras.length, 6);
assert.ok(gltf.images.every((x) => x.bufferView !== undefined));
let leaves = 0,
  objects = 0,
  drops = 0;
const dataStart = 28 + jsonSize;
for (const node of gltf.nodes.filter((n) => n.mesh !== undefined)) {
  const attr = node.extensions?.EXT_mesh_gpu_instancing?.attributes;
  let count = 1;
  if (attr) {
    count = gltf.accessors[attr.TRANSLATION].count;
    for (const k of ['TRANSLATION', 'ROTATION', 'SCALE']) {
      const a = gltf.accessors[attr[k]];
      assert.equal(a.count, count);
      const off = dataStart + gltf.bufferViews[a.bufferView].byteOffset;
      const span = k === 'ROTATION' ? 4 : 3;
      const f = new Float32Array(bytes.buffer, bytes.byteOffset + off, count * span);
      for (let i = 0; i < count; i++) {
        const v = f.subarray(i * span, (i + 1) * span);
        assert.ok(v.every(Number.isFinite));
        if (k === 'SCALE') assert.ok(v.every((q) => q > 0));
        if (k === 'ROTATION') assert.ok(Math.abs(Math.hypot(...v) - 1) < 1e-5);
      }
    }
  }
  objects += count;
  if (node.name.startsWith('leaf')) leaves += count;
  if (node.name.startsWith('dew')) drops += count;
}
assert.ok(leaves > 45000 && objects > 68000 && drops > 2000);
console.log({ objects, leaves, drops, materials: gltf.materials.length, cameras: gltf.cameras.length });
