import { createContext, useContext, useEffect, useMemo, useState, type ReactNode } from "react";
import { useParty, type Party } from "../../lib/useParty";

type TaffParty = Party & {
  /** Messages that came in since the shared chat was last open. */
  unread: number;
  /** The shared chat is on screen, or not any more. */
  watchChat: (visible: boolean) => void;
};

const Context = createContext<TaffParty | null>(null);

/** One Party for all the projects of Taff. `path`: any of its folders. */
export function PartyProvider({ path, children }: { path: string; children: ReactNode }) {
  const [chatVisible, watchChat] = useState(false);
  const party = useParty(path, "classic", chatVisible);
  const count = party.state?.messages.length ?? 0;
  const [seen, setSeen] = useState(0);
  useEffect(() => {
    if (chatVisible || count < seen) setSeen(count);
  }, [chatVisible, count, seen]);
  const value = useMemo(() => ({ ...party, unread: Math.max(0, count - seen), watchChat }), [party, count, seen]);
  return <Context.Provider value={value}>{children}</Context.Provider>;
}

export function useTaffParty(): TaffParty {
  const party = useContext(Context);
  if (!party) throw new Error("useTaffParty outside of PartyProvider");
  return party;
}
