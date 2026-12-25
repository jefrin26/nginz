import { createContext, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from "react";

type Guard = { active: boolean; discard?: () => void } | null;
type ContextValue = { guard: Guard; setGuard: (guard: Guard) => void };

const DirtyGuardContext = createContext<ContextValue | null>(null);

export function DirtyGuardProvider({ children }: { children: ReactNode }) {
  const [guard, setGuard] = useState<Guard>(null);

  useEffect(() => {
    if (!guard?.active) return;
    const onBeforeUnload = (event: BeforeUnloadEvent) => {
      event.preventDefault();
      event.returnValue = "";
    };
    window.addEventListener("beforeunload", onBeforeUnload);
    return () => window.removeEventListener("beforeunload", onBeforeUnload);
  }, [guard?.active]);

  const value = useMemo(() => ({ guard, setGuard }), [guard]);
  return <DirtyGuardContext.Provider value={value}>{children}</DirtyGuardContext.Provider>;
}

export function useDirtyGuardContext(): ContextValue {
  const value = useContext(DirtyGuardContext);
  if (!value) throw new Error("useDirtyGuardContext must be used inside DirtyGuardProvider");
  return value;
}

/** Register unsaved-edit state so in-app navigation and page unload ask first. */
export function useDirtyGuard(active: boolean, discard?: () => void): void {
  const { setGuard } = useDirtyGuardContext();
  const discardRef = useRef(discard);
  discardRef.current = discard;

  useEffect(() => {
    if (!active) {
      setGuard(null);
      return;
    }
    setGuard({ active: true, discard: () => discardRef.current?.() });
    return () => setGuard(null);
  }, [active, setGuard]);
}
