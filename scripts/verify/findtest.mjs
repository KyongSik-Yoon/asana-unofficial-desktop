// 사용: node scripts/verify/findtest.mjs — 내 작업 중 이름이 "[asana-desktop 테스트]" 로 시작하는 것(지울 대상)을 출력. 데몬이 떠 있어야 함.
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
const me = JSON.parse(execFileSync('curl', ['-s', '--unix-socket', SOCK, 'http://x/v1/me']));
const mt = JSON.parse(execFileSync('curl', ['-s', '--unix-socket', SOCK, 'http://x/v1/my-tasks?workspace=' + me.workspace.gid]));
console.log(JSON.stringify(mt.tasks.filter(t => t.name.startsWith('[asana-desktop 테스트]')).map(t => ({gid: t.gid, name: t.name}))));
