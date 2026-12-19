import { useQuery, useQueryClient } from "@tanstack/react-query";
import { api } from "../api/client";
import type { SessionDto } from "../bindings/SessionDto";

/** Session state and the three auth actions the React view can trigger. */
export function useSessionViewModel() {
  const queryClient = useQueryClient();
  const query = useQuery({
    queryKey: ["session"],
    queryFn: api.session,
    retry: false,
    staleTime: 30_000,
  });

  const refresh = async () => {
    await queryClient.invalidateQueries();
    await query.refetch();
  };

  const setup = async (username: string, password: string): Promise<void> => {
    await api.setup(username, password);
    await refresh();
  };

  const login = async (username: string, password: string): Promise<void> => {
    await api.login(username, password);
    await refresh();
  };

  const logout = async (): Promise<void> => {
    await api.logout();
    await refresh();
  };

  return {
    session: (query.data ?? null) as SessionDto | null,
    isLoading: query.isLoading,
    error: query.error,
    setup,
    login,
    logout,
    refetch: query.refetch,
  };
}
