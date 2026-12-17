import { createOneKitClient } from "@voxire/api";
import { useQuery } from "@tanstack/react-query";
import { ReasonServiceClient } from "@voxire/voxie/pos/reason/v1/client";
import type { ReasonList } from "@voxire/voxie/pos/reason/v1/types";
import { usePosQueryScope } from "../../hooks/usePosQueryScope";
import { useReasonListStore } from "../../stores/reasonListStore";
import type { ReasonKind } from "./reasonChoice";

const reasonClient = createOneKitClient(ReasonServiceClient, "pos");

export interface UseReasonListResult {
  /** The owner's list; undefined while loading or when it has never been read. */
  list: ReasonList | undefined;
  loading: boolean;
  /** True when the last read failed or the till is offline; a list read earlier is still kept. */
  failed: boolean;
}

/**
 * The reasons the owner set for kind. The till keeps each list it reads, so a
 * till that starts again offline still offers them. The business is in the key
 * and on the kept lists, so a till that switches business never offers the
 * other business's reasons.
 */
export function useReasonList(
  kind: ReasonKind,
  enabled = true,
): UseReasonListResult {
  const { businessId } = usePosQueryScope();
  const kept = useReasonListStore((s) =>
    s.businessId === businessId ? s.lists[kind] : undefined,
  );
  const query = useQuery({
    queryKey: ["pos-reason-list", businessId, kind],
    queryFn: async (): Promise<ReasonList> => {
      const answer = await reasonClient.getReasonList({ kind });
      if (!answer.list)
        throw new Error("The reason list was missing from the answer");
      if (businessId)
        useReasonListStore.getState().keep(businessId, kind, answer.list);
      return answer.list;
    },
    enabled,
    staleTime: 5 * 60 * 1000,
    retry: 1,
  });
  const list = query.data ?? kept;
  return {
    list,
    loading: query.isLoading && !list,
    failed: query.isError || query.isPaused,
  };
}
