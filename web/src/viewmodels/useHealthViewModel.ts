import { useQuery } from "@tanstack/react-query";
import { api } from "../api/client";

export function useHealthViewModel() {
  const query = useQuery({
    queryKey: ["health"],
    queryFn: api.health,
    refetchInterval: 10_000,
  });
  return {
    health: query.data ?? null,
    error: query.error,
  };
}
