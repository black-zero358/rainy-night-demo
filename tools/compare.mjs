// Keep the comparison usable when copied away from the source or taken offline.
import { mkdir, readFile, writeFile } from 'node:fs/promises';

const dir = 'dist/v2';
const template = await readFile('docs/compare.html', 'utf8');
const marker = "const source = name => name + '.jpg';";
if (!template.includes(marker)) throw new Error('Missing image resolver in docs/compare.html');
const pictures = {};
for (const id of [
  'before', 'cover', 'before-late', 'after-late', 'maple', 'opaque',
  'pile', 'pile-opaque', 'cycles-maple', 'avenue', 'cycles-avenue',
]) {
  pictures[id] = 'data:image/jpeg;base64,' + await readFile('docs/' + id + '.jpg', 'base64');
}
const inline = 'const pictures = ' + JSON.stringify(pictures) + ';\n    const source = name => pictures[name];';
await mkdir(dir, { recursive: true });
await writeFile(dir + '/RainyNight-Compare.html', template.replace(marker, () => inline));
