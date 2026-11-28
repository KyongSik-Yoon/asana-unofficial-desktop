// 사용: node scripts/verify/deltest.mjs <gid> — 데몬을 거쳐 테스트 작업만 지운다(이름이 "[asana-desktop 테스트]" 로 시작하지 않으면 거부).
import { execFileSync } from 'child_process';
import { statSync } from 'fs';
import { homedir } from 'os';
import { join } from 'path';

function resolveSocketPath() {
  if (process.env.ASANA_DESKTOP_SOCKET) return process.env.ASANA_DESKTOP_SOCKET;
  if (process.env.XDG_RUNTIME_DIR) {
    try {
      if (statSync(process.env.XDG_RUNTIME_DIR).isDirectory()) {
        return join(process.env.XDG_RUNTIME_DIR, 'asana-desktop.sock');
      }
    } catch {}
  }
  const cfgBase = process.env.XDG_CONFIG_HOME || join(homedir(), '.config');
  return join(cfgBase, 'asana-desktop', 'daemon.sock');
}

const SOCK = resolveSocketPath();
const gid = process.argv[2];
if (!/^[0-9]+$/.test(gid || '')) { console.log('bad gid'); process.exit(1); }
const t = JSON.parse(execFileSync('curl', ['-s', '--unix-socket', SOCK, 'http://x/v1/tasks/' + gid]));
const name = t.row?.name ?? t.name ?? '';
if (!name.startsWith('[asana-desktop 테스트]')) { console.log('refusing: name mismatch'); process.exit(1); }
console.log('delete', execFileSync('curl', ['-s', '-o', '/dev/null', '-w', '%{http_code}', '--unix-socket', SOCK, '-X', 'DELETE', 'http://x/v1/tasks/' + gid]).toString());
