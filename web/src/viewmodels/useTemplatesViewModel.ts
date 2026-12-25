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
    await queryClient.invalidateQueries({ queryKey: ["routes"] });
    await queryClient.invalidateQueries({ queryKey: ["status"] });
  };

  const create = async (input: CreateTemplateDto) => {
    const created = await api.createTemplate(input);
    await refresh();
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

  return {
    templates: query.data ?? null,
    isLoading: query.isLoading,
    error: query.error,
    refetch: query.refetch,
    create,
    save,
    remove,
    validate: api.validateTemplate,
    preview: api.previewTemplate,
    builtin: api.builtinTemplate,
  };
}
