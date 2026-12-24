import { useCallback, useRef, useState } from "react";
import { api, errorCode, errorMessage } from "../lib/bridge";
import { mensagemDoErro } from "../lib/erros";
import { t as tr } from "../lib/i18n";
import { eBackup } from "../lib/modoDaPasta";
import type { NewProfile, Profile, Snapshot } from "../lib/types";

type NotifyFn = (message: string, kind?: "info" | "ok" | "error") => void;

export function useProfiles(
  notify: NotifyFn,
  setSnapshot: (snapshot: Snapshot) => void,
) {
  const [profiles, setProfiles] = useState<Profile[]>([]);
  // Lista mais recente, sem esperar o próximo desenho: edições em fila partem
  // do que o backend acabou de confirmar.
  const profilesRef = useRef(profiles);
  profilesRef.current = profiles;
  // Uma edição por pasta de cada vez (`update_profile` grava o perfil inteiro).
  const filaDeEdicao = useRef(new Map<string, Promise<unknown>>());

  // Pastas sendo removidas: um backup interrompido devolve arquivos antes, e isso
  // pode levar até um minuto.
  const [removendo, setRemovendo] = useState<string[]>([]);

  const refreshProfiles = useCallback(async () => {
    setProfiles(await api.listProfiles());
  }, []);

  const syncProfile = useCallback(
    async (id: string, resync = false, force = false) => {
      try {
        const snapshot = await api.startSync(id, resync, force);
        setSnapshot(snapshot);
        const pasta = profilesRef.current.find((item) => item.id === id);
        // As pastas sincronizam uma de cada vez: o pedido pode ter ficado na fila.
        notify(
          snapshot.queuedProfiles?.includes(id)
            ? tr("Na fila: começa quando a outra pasta terminar.")
            : pasta && eBackup(pasta)
              ? tr("Backup iniciado.")
              : tr("Sincronização iniciada."),
          "ok",
        );
      } catch (cause) {
        // Pasta já sincronizando, outra na vez de uma confirmação, ou exclusões
        // barradas à espera da escolha: nada falhou, só não dá para iniciar.
        const semFalha = ["pasta_sincronizando", "confirmar_depois", "escolha_pendente"];
        notify(
          mensagemDoErro(cause),
          semFalha.includes(errorCode(cause) ?? "") ? "info" : "error",
        );
      }
    },
    [notify, setSnapshot],
  );

  // Devolve se o backend aceitou a alteração, para a tela só fechar o que
  // editava quando deu certo. `mensagem` troca o aviso de sucesso.
  // Recebe só os campos alterados (e o `id`): o perfil enviado é montado sobre a
  // versão mais recente da pasta, na vez da edição. Assim duas edições rápidas
  // (interruptor + intervalo) ou um modal aberto há tempo não desfazem uma à
  // outra nem devolvem campos antigos (lastSync, lastError...).
  const updateProfile = useCallback(
    (alteracao: Pick<Profile, "id"> & Partial<Profile>, mensagem?: string): Promise<boolean> => {
      const id = alteracao.id;
      const anterior = filaDeEdicao.current.get(id) ?? Promise.resolve();
      const vez = anterior.then(async (): Promise<boolean> => {
        const antes = profilesRef.current.find((item) => item.id === id);
        try {
          const updated = await api.updateProfile({ ...antes, ...alteracao } as Profile);
          profilesRef.current = profilesRef.current.map((item) =>
            item.id === updated.id ? updated : item,
          );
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
      });
      filaDeEdicao.current.set(id, vez);
      void vez.finally(() => {
        if (filaDeEdicao.current.get(id) === vez) filaDeEdicao.current.delete(id);
      });
      return vez;
    },
    [notify],
  );

  const deleteProfile = useCallback(
    async (id: string) => {
      setRemovendo((ids) => [...ids, id]);
      try {
        await api.deleteProfile(id);
        await refreshProfiles();
        notify(tr("Pasta removida."), "ok");
      } catch (cause) {
        notify(errorMessage(cause), "error");
      } finally {
        setRemovendo((ids) => ids.filter((item) => item !== id));
      }
    },
    [notify, refreshProfiles],
  );

  const addFolder = useCallback(
    // `verAntes`: a pasta nasce desativada, para a prévia vir antes de qualquer
    // sincronização.
    async (
      input: Omit<NewProfile, "enabled">,
      verAntes = false,
    ): Promise<Profile> => {
      const profile = await api.createProfile({ ...input, enabled: !verAntes });
      profilesRef.current = [...profilesRef.current, profile];
      setProfiles((items) => [...items, profile]);
      if (verAntes) return profile;
      const backup = eBackup(profile);
      notify(
        backup
          ? tr("Pasta adicionada. Fazendo o primeiro backup…")
          : tr("Pasta adicionada. Sincronizando pela primeira vez…"),
        "ok",
      );
      // Num backup não há o que juntar: forçar só pularia as conferências dele.
      void syncProfile(profile.id, !backup);
      return profile;
    },
    [notify, syncProfile],
  );

  return {
    profiles,
    removendo,
    setProfiles,
    refreshProfiles,
    syncProfile,
    updateProfile,
    deleteProfile,
    addFolder,
  };
}
