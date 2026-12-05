import { useCallback, useState } from "react";
import { api, errorCode, errorMessage } from "../lib/bridge";
import { t as tr } from "../lib/i18n";
import type { Profile, Snapshot } from "../lib/types";

type NotifyFn = (message: string, kind?: "info" | "ok" | "error") => void;

export function useProfiles(
  notify: NotifyFn,
  setSnapshot: (snapshot: Snapshot) => void,
) {
  const [profiles, setProfiles] = useState<Profile[]>([]);

  const refreshProfiles = useCallback(async () => {
    setProfiles(await api.listProfiles());
  }, []);

  const syncProfile = useCallback(
    async (id: string, resync = false, force = false) => {
      try {
        setSnapshot(await api.startSync(id, resync, force));
        notify(tr("Sincronização iniciada."), "ok");
      } catch (cause) {
        // Pasta já sincronizando: nada falhou, só não há o que iniciar.
        notify(errorMessage(cause), errorCode(cause) === "pasta_sincronizando" ? "info" : "error");
      }
    },
    [notify, setSnapshot],
  );

  // Devolve se o backend aceitou a alteração, para a tela só fechar o que
  // editava quando deu certo. `mensagem` troca o aviso de sucesso.
  const updateProfile = useCallback(
    async (profile: Profile, mensagem?: string): Promise<boolean> => {
      try {
        const updated = await api.updateProfile(profile);
        const antes = profiles.find((item) => item.id === updated.id);
        setProfiles((items) =>
          items.map((item) => (item.id === updated.id ? updated : item)),
        );
        notify(
          mensagem ??
            (antes && antes.enabled === updated.enabled
              ? tr("Alterações salvas.")
              : updated.enabled
                ? tr("Pasta ativada.")
                : tr("Pasta desativada.")),
          "ok",
        );
        return true;
      } catch (cause) {
        notify(errorMessage(cause), "error");
        return false;
      }
    },
    [notify, profiles],
  );

  const deleteProfile = useCallback(
    async (id: string) => {
      try {
        await api.deleteProfile(id);
        await refreshProfiles();
        notify(tr("Pasta removida."), "ok");
      } catch (cause) {
        notify(errorMessage(cause), "error");
      }
    },
    [notify, refreshProfiles],
  );

  const addFolder = useCallback(
    async (input: { account: string; remotePath: string; localPath: string }) => {
      const profile = await api.createProfile({ ...input, enabled: true });
      setProfiles((items) => [...items, profile]);
      notify(tr("Pasta adicionada. Sincronizando pela primeira vez…"), "ok");
      void syncProfile(profile.id, true);
    },
    [notify, syncProfile],
  );

  return {
    profiles,
    setProfiles,
    refreshProfiles,
    syncProfile,
    updateProfile,
    deleteProfile,
    addFolder,
  };
}
