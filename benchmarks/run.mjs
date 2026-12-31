import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import {
  copyFileSync, existsSync, lstatSync, mkdirSync, mkdtempSync, readdirSync,
  readFileSync, rmSync, writeFileSync,
} from 'node:fs';
import { homedir, tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { parseArgs } from 'node:util';

const here = dirname(fileURLToPath(import.meta.url));
const root = dirname(here);
const reference = 'b9aa87d7b239457c816a331b7c4e4e6c4df8e832';
const projectPaths = ['AGENTS.md', 'README.md', 'Cargo.toml', 'Cargo.lock',
  'src', 'tests', 'examples', 'docs', '.agents', '.codex/agents', '.codex/config.toml'];
const cases = ['bulk-paste', 'response-preview'];
const limitMs = 5 * 60 * 1000;
const responseFields = {
  limit_bytes: { type: 'integer' },
  received_function: { type: 'string' },
  decompressed_function: { type: 'string' },
  original_byte_modes: { type: 'array', items: { type: 'string' } },
  test: { type: 'string' },
};

export function parseTurn(stdout) {
  let usage = null;
  let answer = '';
  let failed = false;
  let completed = false;
  let shellCommands = 0;
  let failedShellCommands = 0;
  for (const line of stdout.split(/\r?\n/).filter(line => line.trim())) {
    let event;
    try {
      event = JSON.parse(line);
    } catch {
      return { usage: null, answer: '', valid: false, shellCommands, failedShellCommands };
    }
    if (event?.type === 'turn.completed') {
      if (completed) failed = true;
      completed = true;
      usage = event.usage;
    } else if (event?.type === 'turn.failed' || event?.type === 'error') {
      failed = true;
    } else if (event?.type === 'item.completed' && event.item?.type === 'agent_message') {
      answer = event.item.text;
    } else if (event?.type === 'item.completed' && event.item?.type === 'command_execution') {
      shellCommands++;
      if (event.item.status === 'failed' || event.item.exit_code !== 0) failedShellCommands++;
    }
  }
  const counts = ['input_tokens', 'cached_input_tokens', 'output_tokens', 'reasoning_output_tokens'];
  const validUsage = counts.every(key => Number.isSafeInteger(usage?.[key]) && usage[key] >= 0)
    && usage.cached_input_tokens <= usage.input_tokens
    && usage.reasoning_output_tokens <= usage.output_tokens;
  return {
    usage: validUsage ? Object.fromEntries(counts.map(key => [key, usage[key]])) : null,
    answer,
    valid: completed && !failed,
    shellCommands,
    failedShellCommands,
  };
}

export function previewFailures(answer) {
  try {
    const data = JSON.parse(answer);
    const checks = {
      limit_bytes: data.limit_bytes === 524288,
      received_function: data.received_function === 'read_reply',
      decompressed_function: data.decompressed_function === 'decode_entity',
      original_byte_modes: Array.isArray(data.original_byte_modes)
        && data.original_byte_modes.length === 2
        && data.original_byte_modes.includes('Base64')
        && data.original_byte_modes.includes('Hex'),
      test: data.test === 'content_decoding_is_bounded_and_binary_modes_use_received_bytes',
    };
    return Object.keys(checks).filter(key => !checks[key]);
  } catch {
    return ['answer_json'];
  }
}

function run(exe, args, cwd = root, options = {}) {
  return spawnSync(exe, args, {
    cwd, timeout: limitMs, encoding: 'utf8', windowsHide: true, maxBuffer: 8 * 1024 * 1024,
    ...options,
  });
}

function required(exe, args) {
  const result = run(exe, args);
  if (result.status !== 0) throw new Error(`${exe} ${args[0]} failed. ${result.error?.message ?? result.stderr.trim()}`);
  return result.stdout;
}

function startSnapshot(ref, scratch, checkout) {
  const revision = required('git', ['rev-parse', '--verify', '--end-of-options',
    `${ref === 'worktree' ? 'HEAD' : ref}^{commit}`]).trim();
  mkdirSync(checkout);
  if (ref === 'worktree') {
    const files = required('git', ['ls-files', '-z', '--cached', '--others', '--exclude-standard',
      '--', ...projectPaths]).split('\0').filter(Boolean);
    for (const name of new Set(files)) {
      const source = join(root, name);
      if (!existsSync(source)) continue;
      if (!lstatSync(source).isFile()) throw new Error(`Expected a regular file at ${name}.`);
      const target = join(checkout, name);
      mkdirSync(dirname(target), { recursive: true });
      copyFileSync(source, target);
    }
  } else {
    const names = required('git', ['ls-tree', '-rz', '--name-only', revision,
      '--', ...projectPaths]).split('\0').filter(Boolean);
    const archive = join(scratch, 'snapshot.tar');
    required('git', ['archive', '--format=tar', `--output=${archive}`, revision, '--', ...names]);
    required('tar', ['-xf', archive, '-C', checkout]);
  }
  return revision;
}

function fileHashes(directory, relative = '', entries = new Map()) {
  for (const name of readdirSync(join(directory, relative)).sort()) {
    const child = relative ? `${relative}/${name}` : name;
    const path = join(directory, child);
    const stat = lstatSync(path);
    if (stat.isDirectory()) fileHashes(directory, child, entries);
    else if (stat.isFile()) entries.set(child, createHash('sha256').update(readFileSync(path)).digest('hex'));
    else throw new Error(`Expected a regular file or directory at ${child}.`);
  }
  return entries;
}

function checkPatch(checkout, before) {
  const after = fileHashes(checkout);
  const changed = [...new Set([...before.keys(), ...after.keys()])]
    .filter(path => before.get(path) !== after.get(path));
  if (changed.length === 0) return 'no-patch';
  if (changed.some(path => !/^src\/request(?:\/[^/]+)?\.rs$/.test(path)
    || !before.has(path) || !after.has(path))) return 'patch-out-of-scope';

  copyFileSync(join(here, 'cases', 'bulk-paste.rs'), join(checkout, 'tests', 'rota_bench_bulk.rs'));
  const cargo = join(homedir(), '.cargo', 'bin', 'cargo.exe');
  const result = run(existsSync(cargo) ? cargo : 'cargo',
    ['test', '--locked', '--offline', '--quiet', '--test', 'request', '--test', 'rota_bench_bulk'],
    checkout, { env: { ...process.env, CARGO_TARGET_DIR: join(root, 'target') } });
  if (result.error || /failed to download|no matching package named/i.test(result.stderr)) {
    return 'test-unavailable';
  }
  return result.status === 0 ? 'passed' : 'test-failed';
}

function measure(options) {
  const localCodex = join(process.env.LOCALAPPDATA ?? '', 'Programs', 'OpenAI', 'Codex', 'bin', 'codex.exe');
  const executable = options.codex ? resolve(options.codex) : existsSync(localCodex) ? localCodex : 'codex';
  const plan = { case: options.case, case_version: 1, ref: options.ref, model: options.model, effort: options.effort };
  const version = options.live ? required(executable, ['--version']).trim() : null;
  if (options.live && run(executable, ['login', 'status']).status !== 0) {
    return { ...plan, cli: version, status: 'authentication-required' };
  }

  const scratch = mkdtempSync(join(tmpdir(), 'rota-benchmark-'));
  const checkout = join(scratch, 'checkout');
  try {
    const revision = startSnapshot(options.ref, scratch, checkout);
    const before = fileHashes(checkout);
    const snapshot = createHash('sha256').update(JSON.stringify([...before])).digest('hex');
    if (!options.live) return { ...plan, revision, snapshot, status: 'dry-run' };

    const readOnly = options.case === 'response-preview';
    const args = ['-a', 'never', '-c', 'agents.enabled=false', 'exec', '--json', '--ephemeral',
      '--ignore-user-config', '--skip-git-repo-check', '--no-subagents', '--no-read-memories',
      '--web-search', 'disabled', '--color', 'never', '--sandbox', readOnly ? 'read-only' : 'workspace-write',
      '--cd', checkout, '--model', options.model, '--effort', options.effort];
    if (readOnly) {
      const schema = join(scratch, 'answer.json');
      writeFileSync(schema, JSON.stringify({ type: 'object', properties: responseFields,
        required: Object.keys(responseFields), additionalProperties: false }));
      args.push('--output-schema', schema);
    }
    const prompt = readFileSync(join(here, 'cases', `${options.case}.md`), 'utf8');
    const startedAt = new Date().toISOString();
    const started = performance.now();
    const result = run(executable, [...args, '-'], checkout, { input: prompt });
    const elapsedMs = Math.round(performance.now() - started);
    const turn = parseTurn(result.stdout ?? '');
    let status;
    let failedChecks;
    if (result.error?.code === 'ETIMEDOUT') status = 'timeout';
    else if (result.status !== 0 || !turn.valid) status = 'codex-failed';
    else if (!turn.usage) status = 'usage-missing';
    else if (!readOnly) status = checkPatch(checkout, before);
    else {
      failedChecks = previewFailures(turn.answer);
      status = failedChecks.length === 0 ? 'passed' : 'answer-failed';
    }
    return { ...plan, revision, snapshot, cli: version, started_at: startedAt, elapsed_ms: elapsedMs,
      status, failed_checks: failedChecks, shell_commands: turn.shellCommands, failed_shell_commands: turn.failedShellCommands,
      usage: turn.usage, total_tokens: turn.usage ? turn.usage.input_tokens + turn.usage.output_tokens : null };
  } finally {
    rmSync(scratch, { recursive: true, force: true });
  }
}

function main() {
  const { values } = parseArgs({ options: {
    case: { type: 'string' }, ref: { type: 'string', default: reference },
    model: { type: 'string', default: 'gpt-6-luna' }, effort: { type: 'string', default: 'low' },
    codex: { type: 'string' }, live: { type: 'boolean' }, help: { type: 'boolean' },
  } });
  if (values.help) {
    console.log('node benchmarks/run.mjs --case bulk-paste|response-preview [--ref worktree|<commit>] [--model <id>] [--effort <level>] [--codex <exe>] [--live]');
    return;
  }
  if (!cases.includes(values.case)) throw new Error('Choose --case bulk-paste or --case response-preview.');
  const result = measure(values);
  console.log(JSON.stringify(result));
  if (!['passed', 'dry-run'].includes(result.status)) process.exitCode = 1;
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  try {
    main();
  } catch (error) {
    console.error(error.message);
    process.exitCode = 1;
  }
}
