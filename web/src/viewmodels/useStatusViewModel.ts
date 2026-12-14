import { useQuery } from "@tanstack/react-query";
import { api } from "../api/client";

export function useStatusViewModel() {
  const query = useQuery({
    queryKey: ["status"],
    queryFn: api.status,
    refetchInterval: 3_000,
  });
  return {
    status: query.data ?? null,
    isLoading: query.isLoading,
    error: query.error,
  };
}
