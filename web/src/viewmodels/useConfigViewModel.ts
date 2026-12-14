import { useQuery } from "@tanstack/react-query";
import { api } from "../api/client";

export function useConfigViewModel() {
  const query = useQuery({
    queryKey: ["config"],
    queryFn: api.config,
    refetchInterval: 5_000,
  });
  return {
    config: query.data ?? null,
    isLoading: query.isLoading,
    error: query.error,
    refetch: query.refetch,
  };
}
