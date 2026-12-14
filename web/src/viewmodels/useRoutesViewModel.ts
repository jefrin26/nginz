import { useQuery } from "@tanstack/react-query";
import { api } from "../api/client";

export function useRoutesViewModel() {
  const query = useQuery({
    queryKey: ["routes"],
    queryFn: api.routes,
    refetchInterval: 3_000,
  });
  const data = query.data;
  return {
    isLoading: query.isLoading,
    error: query.error,
    refetch: query.refetch,
    routes: data?.routes ?? [],
    issues: data?.issues ?? [],
    renderHash: data?.render_hash ?? null,
    lastReconcileMs: data?.last_reconcile_ms ?? null,
    stale: data?.stale ?? true,
    sourceError: data?.source_error ?? null,
  };
}
