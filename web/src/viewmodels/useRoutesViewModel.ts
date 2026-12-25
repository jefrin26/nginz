import { useQuery, useQueryClient } from "@tanstack/react-query";
import { api } from "../api/client";

export function useRoutesViewModel() {
  const queryClient = useQueryClient();
  const query = useQuery({
    queryKey: ["routes"],
    queryFn: api.routes,
    refetchInterval: 3_000,
  });
  const data = query.data;

  const assignTemplate = async (routeId: string, templateId: string | null) => {
    const updated = await api.assignRouteTemplate(routeId, templateId);
    queryClient.setQueryData(["routes"], updated);
    await queryClient.invalidateQueries({ queryKey: ["templates"] });
    await queryClient.invalidateQueries({ queryKey: ["status"] });
    return updated;
  };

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
    assignTemplate,
  };
}
