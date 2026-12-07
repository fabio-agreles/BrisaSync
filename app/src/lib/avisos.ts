import type { ToastItem, ToastKind } from "../components/Toasts";

/// Tempo que um aviso comum (ok/info) fica na tela.
export const TEMPO_AVISO_MS = 4200;

type Atualizar = (fn: (itens: ToastItem[]) => ToastItem[]) => void;

/// Regras dos avisos:
/// - ok e info somem sozinhos;
/// - erro fica até ser dispensado (some em 4 s, a pessoa pode nem ter visto);
/// - o mesmo erro repetido não empilha (a releitura periódica repetiria o aviso).
export function criarGerenciadorDeAvisos(atualizar: Atualizar) {
  let proximo = 1;

  const dismiss = (id: number) => atualizar((itens) => itens.filter((item) => item.id !== id));

  const notify = (message: string, kind: ToastKind = "info") => {
    const id = proximo++;
    atualizar((itens) =>
      kind === "error" && itens.some((item) => item.kind === "error" && item.message === message)
        ? itens
        : [...itens, { id, message, kind }],
    );
    if (kind !== "error") setTimeout(() => dismiss(id), TEMPO_AVISO_MS);
  };

  return { notify, dismiss };
}
