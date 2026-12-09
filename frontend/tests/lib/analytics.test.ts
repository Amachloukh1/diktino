import { afterAll, describe, expect, mock, test } from 'bun:test';
const originalCore = { ...await import('@tauri-apps/api/core') };
afterAll(() => { mock.module('@tauri-apps/api/core', () => originalCore); });

// Diktino: analytics are removed. The stub must never reach the native side.
const invokeMock = mock(async (_command: string, _args?: unknown) => null);
mock.module('@tauri-apps/api/core', () => ({ ...originalCore, invoke: invokeMock }));
const { Analytics } = await import('../../src/lib/analytics');

describe('analytics stub (no telemetry)', () => {
  test('never invokes native commands and reports analytics as disabled', async () => {
    invokeMock.mockClear();
    await Analytics.init();
    await Analytics.track('event', { a: 'b' });
    await Analytics.trackSummaryGenerationCompleted('custom-openai', 'gemini-3.5-flash', true, 1.9);
    await Analytics.trackMeetingStarted('meeting-1');
    expect(await Analytics.isEnabled()).toBe(false);
    expect(invokeMock.mock.calls).toEqual([]);
  });
});
