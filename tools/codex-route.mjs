import { spawn } from 'node:child_process';
import { existsSync, mkdtempSync, readFileSync, rmSync, rmdirSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { createInterface } from 'node:readline';
import { fileURLToPath } from 'node:url';
import { parseArgs } from 'node:util';

const root = dirname(dirname(fileURLToPath(import.meta.url)));
const profiles = {
  luna: { model: 'gpt-6-luna', effort: 'high' },
  terra: { model: 'gpt-6.1-terra', effort: 'high' },
  sol: { model: 'gpt-6.2-sol', effort: 'high' },
  astra: { model: 'gpt-6.3-astra', effort: 'medium' },
};
const nextProfile = { luna: 'terra', terra: 'sol', sol: 'astra' };
const permissions = ['read-only', 'workspace-write', 'danger-full-access'];
const outcomes = ['completed', 'needs_deeper_reasoning', 'blocked'];
const outcomeSchema = {
  type: 'object',
  properties: {
    status: { type: 'string', enum: outcomes },
    summary: { type: 'string' },
    evidence: { type: 'string' },
  },
  required: ['status', 'summary', 'evidence'],
  additionalProperties: false,
};
const mechanical = /\b(typos?|erros? de digitacao|erros? de ortografia|broken links?|links? quebrados?|pontuacao)\b/;
const compatibilityRisk = /\b(tls|certificates?|certificados?|credential\w*|credencia\w*|authentication|autenticacao|dpapi|schema migration|migracao de (dados|esquema)|data loss|perda de dados)\b/;
const crossSubsystem = /\b(cross[- ](?:module|subsystem)|multiple subsystems|varios subsistemas|entre subsistemas|whole (?:repo|project)|projeto inteiro|refac?tor\w* (?:complet\w*|ampl\w*)|full refactor)\b/;
const investigation = /\b(debug\w*|investig\w*|regression|regressao|refac?tor\w*|intermitent\w*)\b/;
const focused = /\b(readme|doc(?:s|umentation)?|documentacao|mensagem de erro|error message|unit test|teste unitario|testes unitarios|rename|renome\w*|label|rotulo)\b/;

export function selectProfile(prompt) {
  const text = prompt.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase();
  if (mechanical.test(text)) {
    return { tier: 'luna', ...profiles.luna, effort: 'low', reason: 'mechanical edit' };
  }
  if (compatibilityRisk.test(text)) {
    return { tier: 'sol', ...profiles.sol, effort: 'xhigh', reason: 'compatibility or credential risk' };
  }
  if (crossSubsystem.test(text)) {
    return { tier: 'sol', ...profiles.sol, reason: 'cross-subsystem work' };
  }
  if (focused.test(text) && !investigation.test(text)) {
    return { tier: 'luna', ...profiles.luna, reason: 'focused maintenance' };
  }
  return { tier: 'terra', ...profiles.terra, reason: 'implementation or investigation' };
}

export function selectPermission(options) {
  const permission = options.permission ?? (options['read-only'] ? 'read-only' : 'workspace-write');
  if (!permissions.includes(permission)) {
    throw new Error(`Invalid permission mode. Choose ${permissions.join(', ')}.`);
  }
  if (options['read-only'] && permission !== 'read-only') {
    throw new Error('--read-only conflicts with a writable --permission mode.');
  }
  return permission;
}

function parseOutcome(raw) {
  const result = JSON.parse(raw);
  if (!outcomes.includes(result?.status) || typeof result.summary !== 'string'
    || !result.summary.trim() || typeof result.evidence !== 'string'
    || (result.status !== 'completed' && !result.evidence.trim())) {
    throw new Error('Codex did not return a valid task outcome.');
  }
  return result;
}

export function createTurnReader() {
  const turn = { session: null, completed: false, failed: false, usage: null };
  return {
    turn,
    accept(line) {
      if (!line.trim()) return;
      const event = JSON.parse(line);
      if (event.type === 'thread.started') turn.session = event.thread_id;
      if (event.type === 'turn.completed') {
        turn.completed = true;
        const usage = event.usage;
        if (['input_tokens', 'cached_input_tokens', 'output_tokens'].every(
          key => Number.isSafeInteger(usage?.[key]) && usage[key] >= 0,
        ) && usage.cached_input_tokens <= usage.input_tokens) turn.usage = usage;
      }
      if (event.type === 'turn.failed' || event.type === 'error') turn.failed = true;
    },
  };
}

export async function runWithRouting(prompt, runTurn) {
  const profile = selectProfile(prompt);
  const first = await runTurn(profile, prompt);
  const tier = nextProfile[profile.tier];
  if (first.outcome.status !== 'needs_deeper_reasoning' || !tier || !first.session) return first.outcome;

  const next = { tier, ...profiles[tier], reason: 'unresolved technical blocker' };
  const followUp = 'Continue the original task from the current workspace and conversation. '
    + 'Check existing changes and verification before editing. Use the previous turn’s reported technical blocker. '
    + 'This is the final attempt. Report completed work or the exact remaining blocker.';
  const second = await runTurn(next, followUp, first.session);
  return second.outcome;
}

function readCodexTurn(executable, args, prompt) {
  return new Promise((resolveTurn, reject) => {
    const child = spawn(executable, args, { cwd: root, windowsHide: true, stdio: ['pipe', 'pipe', 'inherit'] });
    const { turn, accept } = createTurnReader();
    let protocolError = false;
    child.on('error', reject);
    child.stdin.on('error', reject);
    createInterface({ input: child.stdout }).on('line', line => {
      try {
        accept(line);
      } catch {
        protocolError = true;
      }
    });
    child.on('close', (code, signal) => {
      if (code !== 0 || !turn.completed || turn.failed || protocolError) {
        reject(new Error(`Codex turn failed (${signal ?? code ?? 'invalid event stream'}).`));
      } else {
        resolveTurn(turn);
      }
    });
    child.stdin.end(prompt, 'utf8');
  });
}

async function runTask(prompt, options) {
  const windowsInstall = process.env.LOCALAPPDATA
    && join(process.env.LOCALAPPDATA, 'Programs', 'OpenAI', 'Codex', 'bin', 'codex.exe');
  const executable = options.codex ? resolve(options.codex)
    : windowsInstall && existsSync(windowsInstall) ? windowsInstall : 'codex';
  const permission = selectPermission(options);
  const scratch = mkdtempSync(join(tmpdir(), 'rota-route-'));
  const schema = join(scratch, 'outcome.json');
  const answer = join(scratch, 'answer.json');
  try {
    writeFileSync(schema, JSON.stringify(outcomeSchema));
    const outcome = await runWithRouting(prompt, async (profile, task, session) => {
      if (session && !/^[a-f0-9]{8}(?:-[a-f0-9]{4}){3}-[a-f0-9]{12}$/i.test(session)) {
        throw new Error('Codex returned an invalid session ID.');
      }
      rmSync(answer, { force: true });
      console.error(`[rota] ${profile.model} / ${profile.effort} (${profile.reason})`);
      console.error(`[rota] permission: ${permission}`);
      if (permission === 'danger-full-access') {
        console.error('[rota] WARNING: danger-full-access disables sandbox isolation and approval prompts.');
      }
      const args = ['-a', 'never', '-s', permission, 'exec', '--no-subagents',
        ...(session ? ['resume'] : ['--cd', root]), '--model', profile.model, '--effort', profile.effort,
        '--json', '--output-schema', schema, '--output-last-message', answer, ...(session ? [session] : []), '-'];
      const instructions = [
        'Complete the task in the Rota repository under the normal project instructions.',
        'Return the structured outcome with a concise user-facing summary and verification or blocker evidence.',
        'Use needs_deeper_reasoning only when investigation found a specific unresolved technical issue that another model could help resolve.',
        'Use blocked for missing access, permissions, dependencies, or information that requires the user.',
        'Use completed when the requested work is done, including for read-only questions.',
      ];
      const turn = await readCodexTurn(executable, args, `${instructions.join('\n')}\n\nTask:\n${task}`);
      if (turn.usage) {
        const { input_tokens, cached_input_tokens, output_tokens } = turn.usage;
        console.error(`[rota] tokens: ${input_tokens} input, ${cached_input_tokens} cached, ${output_tokens} output`);
      }
      return { session: turn.session ?? session, outcome: parseOutcome(readFileSync(answer, 'utf8')) };
    });
    console.log(outcome.summary);
    if (outcome.evidence.trim() && outcome.status !== 'completed') console.error(outcome.evidence);
    return outcome.status === 'completed' ? 0 : 1;
  } finally {
    rmSync(answer, { force: true });
    rmSync(schema, { force: true });
    rmdirSync(scratch);
  }
}

async function main() {
  const { values, positionals } = parseArgs({ allowPositionals: true, options: {
    'dry-run': { type: 'boolean' },
    'read-only': { type: 'boolean' },
    permission: { type: 'string' },
    codex: { type: 'string' },
    help: { type: 'boolean' },
  } });
  if (values.help) {
    console.log('node tools/codex-route.mjs [--dry-run] [--permission read-only|workspace-write|danger-full-access] [--codex <exe>] "<task>"');
    console.log('The default permission is workspace-write. --read-only is an alias for --permission read-only.');
    return 0;
  }
  const prompt = positionals.join(' ').trim();
  if (!prompt) throw new Error('Provide a task. Use --help for usage.');
  const permission = selectPermission(values);
  if (values['dry-run']) {
    console.log(JSON.stringify({ ...selectProfile(prompt), permission }));
    return 0;
  }
  return runTask(prompt, { ...values, permission });
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  try {
    process.exitCode = await main();
  } catch (error) {
    console.error(error.message);
    process.exitCode = 1;
  }
}
