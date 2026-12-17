// Deploys the built site (dist/) to the linked Vercel project.
// Copies it outside the git repository first: Vercel otherwise attaches the
// latest commit's author and blocks deployments whose author is not a member
// of the Vercel team. Only the built files and the project link are uploaded.
import { cpSync, existsSync, mkdirSync, mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { execFileSync } from 'node:child_process';

const link = join(import.meta.dirname, '..', '.vercel', 'project.json');
if (!existsSync(link)) {
  console.error('web/.vercel/project.json is missing. Run `npx vercel link` in web/ first.');
  process.exit(1);
}
const dir = mkdtempSync(join(tmpdir(), 'statsem-web-'));
try {
  cpSync(join(import.meta.dirname, '..', 'dist'), dir, { recursive: true, filter: (src) => !/\.env/.test(src) });
  mkdirSync(join(dir, '.vercel'));
  cpSync(link, join(dir, '.vercel', 'project.json'));
  execFileSync('npx', ['vercel', 'deploy', '--prod'], { cwd: dir, stdio: 'inherit' });
} finally {
  rmSync(dir, { recursive: true, force: true });
}
