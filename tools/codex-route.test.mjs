import assert from 'node:assert/strict';
import test from 'node:test';

import { createTurnReader, runWithRouting, selectProfile } from './codex-route.mjs';

const completed = { status: 'completed', summary: 'Done.', evidence: 'Focused test passed.' };
const needsReasoning = {
  status: 'needs_deeper_reasoning',
  summary: 'The behavior differs on one path.',
  evidence: 'Two focused tests disagree after tracing the inputs.',
};

test('routes task scope without calling a model', () => {
  const cases = [
    ['Corrija um erro de ortografia no README', 'luna', 'low'],
    ['Adicione um teste unitário para a conversão', 'luna', 'high'],
    ['Investigue uma regressão nos testes unitários do visualizador', 'terra', 'high'],
    ['Implemente um novo filtro na barra lateral', 'terra', 'high'],
    ['Refatoração ampla das dependências', 'sol', 'high'],
    ['Corrija a validação de certificados TLS', 'sol', 'xhigh'],
  ];
  for (const [prompt, tier, effort] of cases) {
    const selected = selectProfile(prompt);
    assert.equal(selected.tier, tier, prompt);
    assert.equal(selected.effort, effort, prompt);
  }
});

test('runs once when the first model completes or reports an external blocker', async () => {
  const blocked = { status: 'blocked', summary: 'Access required.', evidence: 'File is missing.' };
  for (const outcome of [completed, blocked]) {
    const calls = [];
    const result = await runWithRouting('Adicione documentação', async (...args) => {
      calls.push(args);
      return { session: 'session-one', outcome };
    });
    assert.equal(calls.length, 1);
    assert.equal(result, outcome);
  }
});

test('escalates at most once and resumes the same session', async () => {
  const calls = [];
  const result = await runWithRouting('Corrija a validação TLS', async (...args) => {
    calls.push(args);
    return { session: 'session-one', outcome: needsReasoning };
  });
  assert.equal(calls.length, 2);
  assert.equal(calls[0][0].tier, 'sol');
  assert.equal(calls[1][0].tier, 'astra');
  assert.equal(calls[1][2], 'session-one');
  assert.equal(result, needsReasoning);
});

test('does not start over when the session ID is missing or the CLI errors', async () => {
  const calls = [];
  await runWithRouting('Refatore o editor', async (...args) => {
    calls.push(args);
    return { outcome: needsReasoning };
  });
  assert.equal(calls.length, 1);
  await assert.rejects(() => runWithRouting('Refatore o editor', async (...args) => {
    calls.push(args);
    throw new Error('CLI failure');
  }), /CLI failure/);
  assert.equal(calls.length, 2);
});

test('reads the session and token counts without exposing tool or reasoning content', () => {
  const reader = createTurnReader();
  const usage = { input_tokens: 600, cached_input_tokens: 250, output_tokens: 10 };
  reader.accept(JSON.stringify({ type: 'thread.started', thread_id: 'session-one' }));
  reader.accept(JSON.stringify({ type: 'item.completed', item: { type: 'reasoning', text: 'ignored' } }));
  reader.accept(JSON.stringify({ type: 'turn.completed', usage }));
  assert.deepEqual(reader.turn, { session: 'session-one', completed: true, failed: false, usage });
});
