import assert from 'node:assert/strict';
import test from 'node:test';

import { parseTurn, previewFailures } from './run.mjs';

const usage = { input_tokens: 900, cached_input_tokens: 600, output_tokens: 250, reasoning_output_tokens: 150 };
const completed = JSON.stringify({ type: 'turn.completed', usage });

test('reads token counts and the final answer from a completed turn', () => {
  const message = text => JSON.stringify({ type: 'item.completed', item: { type: 'agent_message', text } });
  const stdout = [
    message('Working'), message('Done'),
    JSON.stringify({ type: 'item.completed', item: { type: 'command_execution', exit_code: 0 } }),
    JSON.stringify({ type: 'item.completed', item: { type: 'command_execution', status: 'failed' } }),
    JSON.stringify({ type: 'turn.completed', usage: { ...usage, unrelated: 100 } }),
  ].join('\r\n');
  assert.deepEqual(parseTurn(stdout), { usage, answer: 'Done', valid: true, shellCommands: 2, failedShellCommands: 1 });
});

test('does not treat a failed or duplicated turn as successful', () => {
  const failure = JSON.stringify({ type: 'turn.failed' });
  assert.equal(parseTurn(failure).valid, false);
  assert.equal(parseTurn(`${completed}\n${failure}`).valid, false);
  assert.equal(parseTurn(`${completed}\n${completed}`).valid, false);
});

test('distinguishes missing counts, malformed events, and measured zero', () => {
  assert.equal(parseTurn('{"type":"turn.completed"}').usage, null);
  assert.equal(parseTurn('invalid JSON').valid, false);
  assert.equal(parseTurn(JSON.stringify({ type: 'turn.completed',
    usage: { ...usage, cached_input_tokens: 901 } })).usage, null);
  const zero = Object.fromEntries(Object.keys(usage).map(key => [key, 0]));
  assert.deepEqual(parseTurn(JSON.stringify({ type: 'turn.completed', usage: zero })).usage, zero);
});

test('accepts the preview trace only when all requested facts match', () => {
  const expected = {
    limit_bytes: 524288,
    received_function: 'read_reply',
    decompressed_function: 'decode_entity',
    original_byte_modes: ['Hex', 'Base64'],
    test: 'content_decoding_is_bounded_and_binary_modes_use_received_bytes',
  };
  assert.deepEqual(previewFailures(JSON.stringify(expected)), []);
  assert.deepEqual(previewFailures(JSON.stringify({ ...expected, limit_bytes: 512000 })), ['limit_bytes']);
  assert.deepEqual(previewFailures(JSON.stringify({ ...expected, original_byte_modes: ['Raw', 'Hex'] })), ['original_byte_modes']);
  assert.deepEqual(previewFailures('null'), ['answer_json']);
});
