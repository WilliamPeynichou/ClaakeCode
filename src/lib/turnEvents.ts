import type { AgentEvent } from "../types";

type Told = { event: AgentEvent; sequence?: number };

/**
 * Gives each event of the running turns once, in order. The window receives them live, and asks for those it has missed:
 * this answer may come after live events, even after the end of the turn.
 */
export function turnEvents(deliver: (conversationId: string, event: AgentEvent, sequence?: number) => void) {
  /** By conversation. The numbers only grow, from one turn to the next too. */
  const last = new Map<string, number>();
  /** What comes live while an answer is on its way. */
  const behind = new Map<string, Told[]>();

  const receive = (id: string, { event, sequence }: Told) => {
    const waiting = behind.get(id);
    if (waiting) return void waiting.push({ event, sequence });
    if (sequence) {
      if (sequence <= (last.get(id) ?? 0)) return;
      last.set(id, sequence);
    }
    deliver(id, event, sequence);
  };

  return {
    receive,
    /** Asks for what follows the last event received, unless `latest` is already here. */
    async catchUp(id: string, latest: number, ask: (after: number) => Promise<{ events: Told[] }>) {
      const known = last.get(id) ?? 0;
      if (latest <= known || behind.has(id)) return;
      const waiting: Told[] = [];
      behind.set(id, waiting);
      let missed: Told[] = [];
      try {
        missed = (await ask(known)).events;
      } finally {
        if (behind.get(id) === waiting) {
          behind.delete(id);
          [...missed, ...waiting].forEach((told) => receive(id, told));
        }
      }
    },
    /** Another project opens: the answers on their way are for the one before. */
    forget() {
      last.clear();
      behind.clear();
    },
  };
}
