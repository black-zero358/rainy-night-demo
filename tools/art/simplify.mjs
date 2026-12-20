// Binary pipe from mesh.py. Preserve the silhouette and UV seams in the LODs.
import { readFileSync } from 'node:fs';
import { MeshoptSimplifier as mesh } from 'meshoptimizer';
await mesh.ready;
const raw = readFileSync(0);
const [vertices, triangles, count] = new Uint32Array(raw.buffer, raw.byteOffset, 3);
const pos = new Float32Array(raw.buffer, raw.byteOffset + 12, vertices * 8);
const tri = new Uint32Array(raw.buffer, raw.byteOffset + 12 + 32 * vertices, triangles * 3);
const attr = new Float32Array(pos.length);
attr.set(pos.subarray(3));
const [out] = mesh.simplifyWithAttributes(
  tri,
  pos,
  8,
  attr,
  8,
  [0.01, 0.01, 0.01, 0.018, 0.018],
  null,
  count * 3,
  1,
  ['Prune', 'Permissive']
);
process.stdout.write(Buffer.from(out.buffer, out.byteOffset, out.byteLength));
