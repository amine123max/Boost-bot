import { ref } from "vue";
import { accountClient } from "@/lib/api/account-client";
import { serializeManagedModelCatalogForCodexCache } from "@/lib/api/model-catalog";
import { serviceClient } from "@/lib/api/service-client";
import { getAppErrorMessage, isTauriRuntime } from "@/lib/api/transport";
import { notify } from "./useNotifications";

const syncing = ref(false);
let queue = Promise.resolve();

async function writeModels(automatic: boolean) {
  syncing.value = true;
  try {
    // Read after earlier writes have finished, including imports from other dialogs.
    const [catalog, runtime] = await Promise.all([
      accountClient.listManagedModels(false),
      serviceClient.initialize(),
    ]);
    const result = await serviceClient.syncCodexModelsCache({
      models: serializeManagedModelCatalogForCodexCache(catalog.items),
      userAgent: runtime.userAgent,
      automatic,
    });
    if (result.synced) {
      notify(`已同步 ${result.modelsCount} 个模型到 Codex，重启 Codex 后生效`);
    }
  } catch (error) {
    notify(`Codex 模型同步失败，${getAppErrorMessage(error)}`, true);
  } finally {
    syncing.value = false;
  }
}

export function useCodexModels() {
  const desktop = isTauriRuntime();
  function syncCodexModels(automatic = false) {
    if (!desktop) return;
    queue = queue.then(() => writeModels(automatic));
    return queue;
  }
  return { desktop, syncing, syncCodexModels };
}
