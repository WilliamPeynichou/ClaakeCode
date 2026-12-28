import { surfaceOf, test } from '@e2e-dev/web';
import { expect } from 'e2e';
import { engine } from './engine';
import { openTaff } from './taff/taffMock';
import { installTauriMock } from './tauriMock';

/** A turn is over before the window receives what it has asked for: the beginning of this same turn. */
const QUICK = `
  const tauri = window.__TAURI_INTERNALS__;
  const { invoke, transformCallback } = tauri;
  const callbacks = {}, listeners = {};
  tauri.transformCallback = (callback, once) => {
    const id = transformCallback(callback, once);
    callbacks[id] = callback;
    return id;
  };
  const emit = (event, payload) => (listeners[event] ?? []).forEach((id) => callbacks[id]({ event, id, payload }));
  let turn;
  const events = [{ type: 'turn_started' }, { type: 'text_started' }, { type: 'text_chunk', delta: 'Voilà.' }, { type: 'text_finished' }, { type: 'turn_finished' }]
    .map((event, i) => ({ sequence: i + 1, event }));
  tauri.invoke = async (cmd, args) => {
    if (cmd === 'plugin:event|listen') (listeners[args.event] ??= []).push(args.handler);
    if (cmd === 'replay_active_turn_events') return new Promise((answer) => setTimeout(answer, 400, { ...turn, active: true, events: events.slice(0, 4) }));
    if (cmd !== 'send_message') return invoke(cmd, args);
    turn = { workspaceId: args.input.workspacePath, conversationId: args.input.conversationId, startedAtMs: Date.now(), latestSequence: 4 };
    emit('active-turns-changed', { activeTurns: [turn] });
    events.forEach((event) => emit('agent-event', { ...turn, ...event }));
    emit('active-turns-changed', { activeTurns: [] });
    return null;
  };
`;

const isToldOnceAndEnds = async (page: any, composer: string) => {
  await page.locator(composer).first().fill('Bonjour');
  await page.locator(composer).first().press('Enter');
  await page.getByText('Voilà.').first().waitFor();
  await page.waitForTimeout(900);
  expect(await page.getByText('Voilà.').count()).toBe(1);
  expect(await page.getByRole('button', { name: 'Arrêter' }).count()).toBe(0);
};

test('Chat: a quick turn is told once, and ends', async ({ app }) => {
  await app.open('/');
  const page = surfaceOf(engine)!.page();
  await page.addInitScript({ content: `var __name = (f) => f; (${installTauriMock.toString()})({}); ${QUICK}` });
  await page.reload();
  await isToldOnceAndEnds(page, '.chat-col textarea');
});

test('Taff: a quick turn is told once, and ends', async ({ app }) => {
  await isToldOnceAndEnds(await openTaff(app, {}, QUICK), '.taff textarea');
});
