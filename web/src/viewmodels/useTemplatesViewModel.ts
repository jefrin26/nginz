import { useQuery, useQueryClient } from "@tanstack/react-query";
import { api } from "../api/client";
import type { CreateTemplateDto } from "../bindings/CreateTemplateDto";
import type { UpdateTemplateDto } from "../bindings/UpdateTemplateDto";

export function useTemplatesViewModel() {
  const queryClient = useQueryClient();
  const query = useQuery({
    queryKey: ["templates"],
    queryFn: api.templates,
  });

  const refresh = async () => {
    await queryClient.invalidateQueries({ queryKey: ["templates"] });
    await queryClient.invalidateQueries({ queryKey: ["config"] });
    await queryClient.invalidateQueries({ queryKey: ["status"] });
    await queryClient.invalidateQueries({ queryKey: ["routes"] });
  };

  const create = async (input: CreateTemplateDto) => {
    const created = await api.createTemplate(input);
    await queryClient.invalidateQueries({ queryKey: ["templates"] });
    return created;
  };

  const save = async (id: string, input: UpdateTemplateDto) => {
    const updated = await api.updateTemplate(id, input);
    await refresh();
    return updated;
  };

  const remove = async (id: string) => {
    await api.deleteTemplate(id);
    await refresh();
  };

  const activate = async (id: string) => {
    const result = await api.activateTemplate(id);
    await refresh();
    return result;
  };

  return {
    templates: query.data ?? null,
    isLoading: query.isLoading,
    error: query.error,
    refetch: query.refetch,
    create,
    save,
    remove,
    activate,
    validate: api.validateTemplate,
    builtin: api.builtinTemplate,
  };
}
